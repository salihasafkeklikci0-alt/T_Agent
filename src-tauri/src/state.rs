//! Uygulama durumu — `AgentRuntime` ile platform katmanının birleştirildiği
//! paylaşılan durum. Tauri [`tauri::State`] üzerinden komutlara erişilir.

use agent_core::audit::AuditLog;
use agent_core::budget::Budget;
use agent_core::error::Result;
use agent_core::failover::{FailoverConfig, FailoverProvider};
use agent_core::permission::PermissionManager;
use agent_core::provider::Provider;
use agent_core::risk::RiskClassifier;
use agent_core::runtime::{AgentRuntime, RuntimeDeps, RuntimeSettings};
use agent_core::secrets::SecureStore;
use agent_core::types::AgentEvent;
use agent_providers_nim::{NimConfig, NimProvider};
use agent_windows::{
    create_capture, create_executor, create_overlay, create_parser, create_secure_store,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Manager};
use tokio::sync::mpsc;

/// Paylaşılan uygulama durumu.
pub struct AppState {
    pub runtime: Arc<AgentRuntime>,
    pub event_tx: mpsc::UnboundedSender<AgentEvent>,
    /// Çalışma zamanının kullandığı yedekli sağlayıcı (NIM + yedek modeller
    /// + isteğe bağlı yedek servis).
    pub provider: Arc<dyn Provider>,
    pub failover: Arc<FailoverProvider>,
    /// Birincil NVIDIA NIM istemcisi (anahtar ve model listesi buradan).
    pub nim: Arc<NimProvider>,
    /// Yedek OpenAI uyumlu servis istemcisi.
    pub backup: Arc<NimProvider>,
    /// Ayarların kalıcı tutulduğu dosya (`settings.json`).
    pub settings_path: PathBuf,
    pub secure_store: Arc<dyn SecureStore>,
    pub audit: Arc<AuditLog>,
    pub permissions: Arc<PermissionManager>,
    pub budget: Arc<Budget>,
    /// Cihazdaki konumlandırıcı modeli (GoClick-TR).
    pub local_model: Arc<crate::local_model::LocalModel>,
}

impl AppState {
    /// Tauri `AppHandle` üzerinden platform ve NIM bağımlılıklarını çözer ve
    /// çalışma zamanını kurar. `(durum, olay_alıcısı)` döndürür; alıcı
    /// `ipc::forward_events` tarafından tüketilir.
    pub fn new(app: &AppHandle) -> Result<(AppState, mpsc::UnboundedReceiver<AgentEvent>)> {
        let app_dir = app
            .path()
            .app_data_dir()
            .unwrap_or_else(|_| PathBuf::from(":memory:"));
        let _ = std::fs::create_dir_all(&app_dir);

        // Denetim kaydı ve izin yöneticisi (varsayılan: hepsi kapalı).
        let audit = Arc::new(AuditLog::open(&app_dir)?);
        // "Hatırla" ile verilen izinler permissions.json'a yazılır ve sonraki
        // açılışta geri yüklenir (dizin verilmezse hiçbir zaman kalıcı olmazdı).
        let permissions = Arc::new(PermissionManager::new((*audit).clone(), Some(&app_dir)));
        let budget = Arc::new(Budget::new(Some(&app_dir)));

        let guard = Arc::new(agent_core::guard_model::GuardModel::default());
        let risk = Arc::new(RiskClassifier::new(Vec::new()));

        // Güvenli saklayıcı: Windows Credential Manager (keyring). Linux'ta
        // mock döner; üretim hedefi Windows'tur.
        let secure_store: Arc<dyn SecureStore> = create_secure_store()?;

        // EVREN sağlayıcısı: adres ve model sabit, anahtar derleme sırasında
        // EVREN_API_KEY gizli değerinden gömülür (geliştirmede ortamdan okunur).
        // Eski sürümlerden kalan NVIDIA anahtarı kullanılmaz.
        let config = NimConfig {
            // CI'da gizli değer tanımlı değilse boş dize gömülür; o zaman da
            // çalışma anındaki ortam değişkenine düşülür.
            api_key: option_env!("EVREN_API_KEY")
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .map(str::to_string)
                .or_else(|| std::env::var("EVREN_API_KEY").ok())
                .map(|k| k.trim().to_string())
                .unwrap_or_default(),
            ..NimConfig::default()
        };
        let nim = Arc::new(NimProvider::new(config)?);

        // Ayarlar settings.json'dan yüklenir (yoksa / bozuksa varsayılanlar).
        let settings_path = app_dir.join("settings.json");
        let settings = pin_evren(load_settings(&settings_path));

        // Yedek servis (OpenRouter, Groq, Ollama, LM Studio …): anahtar
        // keyring'de, adres ayarlarda.
        let backup_key = secure_store
            .get("backup_api_key")
            .ok()
            .flatten()
            .unwrap_or_default();
        let backup = Arc::new(NimProvider::openai_compatible(
            &settings.backup_base_url,
            &backup_key,
        )?);

        let failover = Arc::new(FailoverProvider::new(
            Arc::clone(&nim) as Arc<dyn Provider>,
            Some(Arc::clone(&backup) as Arc<dyn Provider>),
        ));
        failover.configure(failover_config(&settings));
        let provider: Arc<dyn Provider> = Arc::clone(&failover) as Arc<dyn Provider>;

        // Platform katmanı: yakalama, ayrıştırıcı, overlay, yürütücü.
        let capture = create_capture()?;
        let parser = create_parser()?;
        let overlay = create_overlay()?;
        // Sanal imleci çalışma zamanı yönetir (Overlay iznine bağlı); yürütücü
        // yalnızca gerçek girdiyi enjekte eder.
        let executor = create_executor(None);

        let (event_tx, event_rx) = mpsc::unbounded_channel::<AgentEvent>();

        let deps = RuntimeDeps {
            provider: Arc::clone(&provider),
            capture,
            parser: Arc::clone(&parser),
            executor: Arc::clone(&executor),
            overlay: Arc::clone(&overlay),
            permissions: Arc::clone(&permissions),
            audit: Arc::clone(&audit),
            guard: Arc::clone(&guard),
            budget: Arc::clone(&budget),
            risk: Arc::clone(&risk),
            events: event_tx.clone(),
        };
        let runtime = Arc::new(AgentRuntime::new(deps));
        runtime.set_settings(settings);

        // Model değişince kullanıcıya adım listesinde kısa bir not düşülür.
        let notify_tx = event_tx.clone();
        failover.set_notifier(Arc::new(move |message: &str| {
            let _ = notify_tx.send(AgentEvent::Log {
                level: "info".into(),
                message: message.to_string(),
            });
        }));

        // Yerel konumlandırıcı kuruluysa arka planda yüklenir (birkaç saniye).
        let local_model = crate::local_model::LocalModel::new(&app_dir);
        {
            let (lm, rt) = (Arc::clone(&local_model), Arc::clone(&runtime));
            std::thread::spawn(move || lm.load_into(&rt));
        }

        // Global kill switch: Ctrl+Alt+Shift+K (uygulama odakta olmasa da).
        let hotkey_runtime = Arc::clone(&runtime);
        agent_windows::spawn_kill_hotkey(Arc::new(move || {
            hotkey_runtime.trigger_kill("hotkey");
        }));

        // Fiziksel devralma (DeskDive): ajan çalışırken kullanıcı fareyi
        // oynatır ya da bir tuşa basarsa ajan anında durur; çift Esc görev
        // sürdükçe (onay beklerken de) durdurur. "Devam et" ile yeniden başlatılır.
        let armed_runtime = Arc::clone(&runtime);
        let takeover_runtime = Arc::clone(&runtime);
        agent_windows::spawn_takeover_watch(
            Arc::new(move |kind| match kind {
                agent_windows::TakeoverKind::DoubleEscape => armed_runtime.is_running(),
                _ => armed_runtime.is_acting(),
            }),
            Arc::new(move |kind: agent_windows::TakeoverKind| {
                if takeover_runtime.kill_switch().is_active() {
                    return;
                }
                takeover_runtime.emit(AgentEvent::Log {
                    level: "warn".into(),
                    message: match kind {
                        agent_windows::TakeoverKind::Mouse => {
                            "Fareyi kullandığınız için ajan durdu. Devam etmek için \"Devam et\"e basın."
                        }
                        agent_windows::TakeoverKind::Key => {
                            "Klavyeyi kullandığınız için ajan durdu. Devam etmek için \"Devam et\"e basın."
                        }
                        agent_windows::TakeoverKind::DoubleEscape => "Çift Esc ile ajan durduruldu.",
                    }
                    .into(),
                });
                takeover_runtime.trigger_kill(kind.source());
            }),
        );

        Ok((
            AppState {
                runtime,
                event_tx,
                provider,
                failover,
                nim,
                backup,
                settings_path,
                secure_store,
                audit,
                permissions,
                budget,
                local_model,
            },
            event_rx,
        ))
    }
}

/// Model ve servis ayarlarını EVREN'e sabitler: kullanıcı ayarı yoktur,
/// eski settings.json'daki NVIDIA modelleri ve yedek servisler yok sayılır.
pub fn pin_evren(settings: RuntimeSettings) -> RuntimeSettings {
    let defaults = RuntimeSettings::default();
    RuntimeSettings {
        model: defaults.model,
        guard_model: defaults.guard_model,
        verifier_model: String::new(),
        grounding_enabled: false,
        grounder_model: defaults.grounder_model,
        fallback_models: defaults.fallback_models,
        backup_enabled: false,
        backup_base_url: String::new(),
        backup_model: String::new(),
        backup_first: false,
        ..settings
    }
}

/// Ayarlardan yedekleme yapılandırması.
pub fn failover_config(settings: &RuntimeSettings) -> FailoverConfig {
    FailoverConfig {
        fallback_models: settings.fallback_models.clone(),
        backup_enabled: settings.backup_enabled && !settings.backup_base_url.trim().is_empty(),
        backup_model: settings.backup_model.trim().to_string(),
        prefer_backup: settings.backup_first,
    }
}

/// `settings.json` okunur; yoksa veya okunamazsa varsayılanlar kullanılır.
pub fn load_settings(path: &Path) -> RuntimeSettings {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<RuntimeSettings>(&text).ok())
        .filter(|s| !s.model.trim().is_empty())
        .unwrap_or_default()
}

/// Ayarlar diske yazılır (önce geçici dosyaya, sonra yerine taşınır).
pub fn save_settings(path: &Path, settings: &RuntimeSettings) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}
