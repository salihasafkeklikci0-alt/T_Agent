import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import {
  Badge,
  Button,
  Caption1,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
  DrawerBody,
  DrawerHeader,
  DrawerHeaderTitle,
  FluentProvider,
  MessageBar,
  MessageBarBody,
  MessageBarTitle,
  OverlayDrawer,
  ProgressBar,
  Switch,
  Tab,
  TabList,
  Tooltip,
} from '@fluentui/react-components';
import {
  ArrowClockwise16Regular,
  ArrowUp24Filled,
  Sparkle20Regular,
  CheckmarkCircle20Filled,
  Circle20Regular,
  Cloud20Regular,
  Cursor20Filled,
  CursorClick24Regular,
  CursorHover20Regular,
  Dismiss24Regular,
  DismissCircle20Filled,
  Eye20Regular,
  Flash20Regular,
  Add20Regular,
  Keyboard20Regular,
  Compose20Regular,
  Delete16Regular,
  Navigation24Regular,
  Play24Filled,
  Settings20Regular,
  Stop24Filled,
  SubtractCircle20Regular,
  Speaker216Regular,
  ShieldCheckmark20Regular,
  TextEditStyle24Regular,
} from '@fluentui/react-icons';
import { Orb, orbModeFor } from './Orb';
import { themeFor } from './theme';
import {
  consentPrompt,
  loadVoicePrefs,
  say,
  saveVoicePrefs,
  stopSpeaking,
  type VoicePrefs,
} from './voice';

// ---------------------------------------------------------------------------
// Rust tipleri (serde: snake_case) ile birebir eşleşen tipler
// ---------------------------------------------------------------------------

type AgentState =
  | 'idle'
  | 'planning'
  | 'executing'
  | 'observing'
  | 'awaiting_consent'
  | 'completed'
  | 'failed'
  | 'killed';

type Capability = 'screen_capture' | 'api_access' | 'mouse' | 'keyboard' | 'overlay';
type RiskLevel = 'low' | 'medium' | 'high';
type StepStatus = 'pending' | 'running' | 'done' | 'failed' | 'blocked' | 'skipped';
type ConsentDecision = 'approve' | 'reject' | 'approve_always';

interface Grant {
  capability: Capability;
  enabled: boolean;
  remember: boolean;
  updated_at_ms: number;
  risk: RiskLevel;
}

interface AuditEntry {
  ts_ms: number;
  event: string;
  outcome: string;
  detail: string;
}

interface AgentStateSnapshot {
  state: AgentState;
  goal: string;
  current_step_id?: number | null;
  kill_active: boolean;
}

interface RuntimeSettings {
  model: string;
  guard_llm_enabled: boolean;
  guard_model: string;
  terminology_enabled: boolean;
  thinking: boolean;
  verify_completion: boolean;
  verifier_model: string;
  grounding_enabled: boolean;
  grounder_model: string;
  local_grounder: boolean;
  set_of_marks: boolean;
  fast_path: boolean;
  fallback_models: string[];
  backup_enabled: boolean;
  backup_base_url: string;
  backup_model: string;
  backup_first: boolean;
}

interface LocalModelStatus {
  installed: boolean;
  loaded: boolean;
  downloading: boolean;
  progress: number;
  size_mb: number;
  error?: string | null;
}

interface BudgetStatus {
  daily_spent_usd: number;
  daily_tokens: number;
}

type Action =
  | {
      type: 'click';
      x: number;
      y: number;
      button?: string;
      element_id?: string | null;
    }
  | { type: 'double_click'; x: number; y: number; element_id?: string | null }
  | { type: 'right_click'; x: number; y: number }
  | { type: 'move_mouse'; x: number; y: number }
  | { type: 'type_text'; text: string; element_id?: string | null }
  | { type: 'press_keys'; keys: string[] }
  | { type: 'scroll'; x: number; y: number; dx: number; dy: number }
  | { type: 'wait'; ms: number }
  | { type: 'open_app'; app: string }
  | { type: 'done'; summary: string }
  | { type: 'fail'; reason: string };

interface Plan {
  goal: string;
  thought: string;
  steps: { id: number; intent: string; action: Action }[];
}

type AgentEvent =
  | { kind: 'state'; state: AgentState }
  | { kind: 'stream'; text: string }
  | { kind: 'plan'; plan: Plan }
  | { kind: 'step_start'; step_id: number; intent: string }
  | { kind: 'step_end'; step_id: number; status: StepStatus; detail: string }
  | {
      kind: 'action_request';
      request_id: string;
      action: Action;
      risk: RiskLevel;
      reasons: string[];
      screenshot_png_b64?: string | null;
      app?: string | null;
    }
  | {
      kind: 'permission_request';
      request_id: string;
      capability: Capability;
      reason: string;
      risk: RiskLevel;
    }
  | { kind: 'consent_resolved'; request_id: string; approved: boolean }
  | { kind: 'usage'; model: string; cost_usd: number }
  | { kind: 'guard_alert'; message: string; matched: string[] }
  | {
      kind: 'guard_consent_request';
      request_id: string;
      message: string;
      matched: string[];
      screenshot_png_b64?: string | null;
    }
  | { kind: 'log'; level: string; message: string }
  | { kind: 'done'; summary: string }
  | { kind: 'error'; message: string };

// ---------------------------------------------------------------------------
// Etiketler
// ---------------------------------------------------------------------------

const CAPABILITIES: Capability[] = ['api_access', 'screen_capture', 'mouse', 'keyboard', 'overlay'];

const CAP_LABELS: Record<Capability, string> = {
  screen_capture: 'Ekranı görme',
  api_access: 'Yapay zekâ servisi (EVREN)',
  mouse: 'Fare kontrolü',
  keyboard: 'Klavye kontrolü',
  overlay: 'Yapay zekâ imleci',
};

const STATE_LABELS: Record<AgentState, string> = {
  idle: 'Hazır',
  planning: 'Düşünüyor',
  executing: 'Çalışıyor',
  observing: 'Ekrana bakıyor',
  awaiting_consent: 'Onay bekliyor',
  completed: 'Tamamlandı',
  failed: 'Başarısız',
  killed: 'Durduruldu',
};

const CAP_ICONS: Record<Capability, JSX.Element> = {
  api_access: <Cloud20Regular />,
  screen_capture: <Eye20Regular />,
  mouse: <CursorClick24Regular />,
  keyboard: <Keyboard20Regular />,
  overlay: <CursorHover20Regular />,
};

const CAP_HINTS: Record<Capability, string> = {
  api_access: 'Ekran görüntüsünü modele gönderir',
  screen_capture: 'Ne yapacağına karar vermek için ekrana bakar',
  mouse: 'Sizin yerinize tıklar ve kaydırır',
  keyboard: 'Sizin yerinize yazar ve tuşlara basar',
  overlay: 'Ne yaptığını ekranda mavi imleçle gösterir',
};

/** Sonucu Windows'un Türkçe sesiyle okur. */
function speak(text: string) {
  void say(text, loadVoicePrefs());
}

/** Eller serbest açıksa metni sıraya ekleyerek okur. */
function narrate(text: string, flush = false) {
  const prefs = loadVoicePrefs();
  if (prefs.handsFree) void say(text, prefs, flush);
}

function usePrefersDark(): boolean {
  const query = '(prefers-color-scheme: dark)';
  const [dark, setDark] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const mq = window.matchMedia(query);
    const on = (e: MediaQueryListEvent) => setDark(e.matches);
    mq.addEventListener('change', on);
    return () => mq.removeEventListener('change', on);
  }, []);
  return dark;
}

const RISK_LABELS: Record<RiskLevel, string> = {
  low: 'Düşük risk',
  medium: 'Orta risk',
  high: 'Yüksek risk',
};

const BUSY: AgentState[] = ['planning', 'executing', 'observing', 'awaiting_consent'];

// Ana ekranda yalnızca 4 öneri: ikisi yapay zekâyla, ikisi anında.
const HOME_CHIPS = [
  'Not Defteri\'ni aç ve "Merhaba" yaz',
  "Hesap Makinesi'nde 128 * 46 hesapla",
  'Sesi biraz kıs',
  'Ekran görüntüsü al',
];

// Yazarken çıkan öneriler. fast: modele sorulmadan anında yapılır
// (agent-core/src/fastpath.rs); listeye yalnızca orada sınanan cümleler girer.
const SUGGESTIONS: { text: string; fast: boolean }[] = [
  { text: 'Saat kaç?', fast: true },
  { text: 'Sesi biraz kıs', fast: true },
  { text: 'Sesi aç', fast: true },
  { text: 'Ekran görüntüsü al', fast: true },
  { text: 'Ekranı büyüt', fast: true },
  { text: "WhatsApp'ı aç", fast: true },
  { text: 'Hesap makinesini aç', fast: true },
  { text: "Hesap Makinesi'nde 128 * 46 hesapla", fast: true },
  { text: "Not Defteri'ne merhaba yaz", fast: true },
  { text: 'İndirilenler klasörünü aç', fast: true },
  { text: 'Not Defteri\'ni aç ve "Merhaba" yaz', fast: false },
  { text: "Chrome'u aç ve yarının hava durumuna bak", fast: false },
  { text: "WhatsApp'tan mesaj yaz", fast: false },
];

const norm = (t: string) => t.toLocaleLowerCase('tr').replace(/['’"]/g, '').trim();

/** Yazılan sözcüklerin hepsi öneride geçiyorsa eşleşir ("whats", "hesap 128"). */
export function suggestFor(query: string): { text: string; fast: boolean }[] {
  const words = norm(query).split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  return SUGGESTIONS.filter((s) => {
    const t = norm(s.text);
    return t !== norm(query) && words.every((w) => t.includes(w));
  }).slice(0, 5);
}

// ---------------------------------------------------------------------------
// Akış öğeleri
// ---------------------------------------------------------------------------

type FeedItem =
  | { id: number; kind: 'goal'; text: string }
  | { id: number; kind: 'thought'; text: string }
  | {
      id: number;
      kind: 'step';
      stepId: number;
      text: string;
      status: StepStatus;
      detail?: string;
    }
  | { id: number; kind: 'result'; ok: boolean; text: string }
  | { id: number; kind: 'note'; text: string };

type NewFeedItem =
  | { kind: 'goal'; text: string }
  | { kind: 'thought'; text: string }
  | {
      kind: 'step';
      stepId: number;
      text: string;
      status: StepStatus;
      detail?: string;
    }
  | { kind: 'result'; ok: boolean; text: string }
  | { kind: 'note'; text: string };

interface Consent {
  requestId: string;
  title: string;
  body: string;
  risk: RiskLevel;
  screenshot?: string | null;
  allowAlways: boolean;
}

interface Chat {
  id: string;
  title: string;
  updatedAt: number;
  feed: FeedItem[];
}

const CHATS_KEY = 't_agent.chats.v1';
const MAX_CHATS = 60;

// Sohbetler yalnızca bu bilgisayarda (WebView localStorage) saklanır.
function loadChats(): Chat[] {
  try {
    const raw = localStorage.getItem(CHATS_KEY);
    const chats = raw ? (JSON.parse(raw) as Chat[]) : [];
    // Uygulama kapanırken yarım kalan adımlar "çalışıyor" görünmesin.
    return chats.map((c) => ({
      ...c,
      feed: c.feed.map((it) =>
        it.kind === 'step' && it.status === 'running' ? { ...it, status: 'skipped' } : it,
      ),
    }));
  } catch {
    return [];
  }
}

function newChatId(): string {
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`;
}

function dayLabel(ts: number): string {
  const d = new Date(ts);
  const today = new Date();
  const startOf = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const diff = Math.round((startOf(today) - startOf(d)) / 86_400_000);
  if (diff === 0) return 'Bugün';
  if (diff === 1) return 'Dün';
  if (diff < 7) return 'Bu hafta';
  return d.toLocaleDateString('tr-TR', { month: 'long', year: 'numeric' });
}

let nextId = Date.now();

/** Günün bölümüne göre selam ve başlık (Android'deki dayPartFor ile aynı saatler). */
export function dayPart(hour: number): { greet: string; title: string } {
  if (hour >= 5 && hour <= 10) return { greet: 'Günaydın', title: 'Bu sabah ne yapmamı istersiniz?' };
  if (hour >= 11 && hour <= 16) return { greet: 'İyi günler', title: 'Ne yapmamı istersiniz?' };
  if (hour >= 17 && hour <= 21) return { greet: 'İyi akşamlar', title: 'Bu akşam ne yapmamı istersiniz?' };
  return { greet: 'İyi geceler', title: 'Ne yapmamı istersiniz?' };
}

export default function App() {
  const [snap, setSnap] = useState<AgentStateSnapshot>({
    state: 'idle',
    goal: '',
    kill_active: false,
  });
  const [chats, setChats] = useState<Chat[]>(loadChats);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [sidebarOpen, setSidebarOpen] = useState(() => window.innerWidth >= 760);
  // Olaylar, görevin başlatıldığı sohbete yazılır (kullanıcı başka sohbete geçse bile).
  const runChatId = useRef<string | null>(null);
  const [goal, setGoal] = useState('');
  const [suggestFocus, setSuggestFocus] = useState(false);
  const [suggestIdx, setSuggestIdx] = useState(-1);
  const [showAllQuick, setShowAllQuick] = useState(false);
  const [starting, setStarting] = useState(false);
  const [consents, setConsents] = useState<Consent[]>([]);
  const [showSettings, setShowSettings] = useState(false);

  const [grants, setGrants] = useState<Grant[]>([]);
  const [hasKey, setHasKey] = useState<boolean | null>(null);
  const [settings, setSettings] = useState<RuntimeSettings | null>(null);
  const [localModel, setLocalModel] = useState<LocalModelStatus | null>(null);
  const [budget, setBudget] = useState<BudgetStatus | null>(null);
  const [audit, setAudit] = useState<AuditEntry[]>([]);
  const [notice, setNotice] = useState('');
  // Ayarlar: sade görünümde yalnızca herkesin ihtiyaç duyduğu ayarlar görünür.
  const [advanced, setAdvanced] = useState(() => localStorage.getItem('tagent.advanced') === '1');
  // İlk açılış rehberi: null = gösterme.
  const [onboardStep, setOnboardStep] = useState<number | null>(() =>
    localStorage.getItem('tagent.onboarded') ? null : 0,
  );
  // Görünüm ve ses: yaşlı modu, eller serbest, ses servisi.
  const [voicePrefs, setVoicePrefsState] = useState<VoicePrefs>(loadVoicePrefs);
  const setVoicePrefs = useCallback((p: VoicePrefs) => {
    saveVoicePrefs(p);
    setVoicePrefsState(p);
  }, []);

  const feedEnd = useRef<HTMLDivElement>(null);
  const goalInput = useRef<HTMLTextAreaElement>(null);
  const dark = usePrefersDark();

  const setFeed = useCallback((fn: (prev: FeedItem[]) => FeedItem[]) => {
    const target = runChatId.current;
    if (!target) return;
    setChats((prev) =>
      prev.map((c) => (c.id === target ? { ...c, feed: fn(c.feed), updatedAt: Date.now() } : c)),
    );
  }, []);

  const push = useCallback(
    (item: NewFeedItem) => setFeed((prev) => [...prev, { ...item, id: nextId++ }]),
    [setFeed],
  );

  // Sonuç gelince "…doğrulanıyor…" gibi geçici notlar akıştan kalkar.
  const finishWith = useCallback(
    (item: NewFeedItem) =>
      setFeed((prev) => {
        let end = prev.length;
        while (end > 0) {
          const it = prev[end - 1];
          if (it.kind === 'note' && it.text.trim().endsWith('…')) end--;
          else break;
        }
        return [...prev.slice(0, end), { ...item, id: nextId++ }];
      }),
    [setFeed],
  );

  useEffect(() => {
    try {
      localStorage.setItem(CHATS_KEY, JSON.stringify(chats.slice(0, MAX_CHATS)));
    } catch (e) {
      console.error(e);
    }
  }, [chats]);

  const active = chats.find((c) => c.id === activeId) ?? null;
  const feed = active?.feed ?? [];

  const busy = BUSY.includes(snap.state) || starting;
  const [runStartedAt, setRunStartedAt] = useState<number | null>(null);
  // Son ajan olayının zamanı: uzun sessizlikte "şu an" kartı açıklama gösterir.
  const [lastEventAt, setLastEventAt] = useState<number | null>(null);
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!busy) return;
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [busy]);
  const viewingRun = busy && runChatId.current === activeId;

  // ---------------------------------------------------------------- yükleme

  const refresh = useCallback(async () => {
    try {
      const [s, g, k, st, b] = await Promise.all([
        invoke<AgentStateSnapshot>('agent_state'),
        invoke<Grant[]>('agent_permissions'),
        invoke<boolean>('agent_api_key_present'),
        invoke<RuntimeSettings>('agent_settings'),
        invoke<BudgetStatus>('agent_budget_status'),
      ]);
      setSnap(s);
      setGrants(g);
      setHasKey(k);
      setSettings((prev) => prev ?? st);
      setBudget(b);
    } catch (e) {
      console.error(e);
    }
  }, []);

  const loadAudit = useCallback(async () => {
    try {
      setAudit(await invoke<AuditEntry[]>('agent_audit', { limit: 100 }));
    } catch (e) {
      console.error(e);
    }
  }, []);

  useEffect(() => {
    void refresh();
    const t = setInterval(() => void refresh(), 4000);
    return () => clearInterval(t);
  }, [refresh]);

  useEffect(() => {
    if (showSettings) void loadAudit();
  }, [showSettings, loadAudit]);

  useEffect(() => {
    // Boş ekranda başlık görünür kalsın: yalnızca sohbet varken en alta kaydır.
    if (feed.length > 0) feedEnd.current?.scrollIntoView({ block: 'end' });
  }, [feed, viewingRun]);

  // ---------------------------------------------------------------- olaylar

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    void listen<AgentEvent>('agent-event', (event) => {
      const ev = event.payload;
      if (ev.kind !== 'usage') setLastEventAt(Date.now());
      switch (ev.kind) {
        case 'state':
          setSnap((prev) => ({
            ...prev,
            state: ev.state,
            kill_active: ev.state === 'killed' ? true : prev.kill_active,
          }));
          break;
        case 'plan':
          if (ev.plan.thought) push({ kind: 'thought', text: ev.plan.thought });
          break;
        case 'step_start':
          narrate(ev.intent);
          push({
            kind: 'step',
            stepId: ev.step_id,
            text: ev.intent,
            status: 'running',
          });
          break;
        case 'step_end':
          setFeed((prev) => {
            const next = [...prev];
            for (let i = next.length - 1; i >= 0; i--) {
              const it = next[i];
              if (it.kind === 'step' && it.stepId === ev.step_id) {
                next[i] = { ...it, status: ev.status, detail: ev.detail };
                break;
              }
            }
            return next;
          });
          break;
        case 'action_request':
          narrate(
            consentPrompt('İzin vermeniz gerekiyor.', describeAction(ev.action), ev.risk),
            true,
          );
          setConsents((prev) => [
            ...prev,
            {
              requestId: ev.request_id,
              title: 'Bu eyleme izin veriyor musunuz?',
              body: [describeAction(ev.action), ...ev.reasons].join('\n'),
              risk: ev.risk,
              screenshot: ev.screenshot_png_b64,
              allowAlways: !!ev.app,
            },
          ]);
          break;
        case 'permission_request':
          narrate(
            consentPrompt(`${CAP_LABELS[ev.capability]} izni gerekiyor.`, ev.reason, ev.risk),
            true,
          );
          setConsents((prev) => [
            ...prev,
            {
              requestId: ev.request_id,
              title: `${CAP_LABELS[ev.capability]} izni`,
              body: ev.reason,
              risk: ev.risk,
              allowAlways: true,
            },
          ]);
          break;
        case 'consent_resolved':
          setConsents((prev) => prev.filter((c) => c.requestId !== ev.request_id));
          void refresh();
          break;
        case 'guard_alert':
          push({ kind: 'note', text: ev.message });
          break;
        case 'guard_consent_request':
          setConsents((prev) => [
            ...prev,
            {
              requestId: ev.request_id,
              title: 'Ekranda şüpheli talimat bulundu. Devam edilsin mi?',
              body: [ev.message, `Eşleşen desenler: ${ev.matched.join(', ')}`].join('\n'),
              risk: 'high',
              screenshot: ev.screenshot_png_b64,
              allowAlways: false,
            },
          ]);
          break;
        case 'done':
          narrate(`Bitti. ${splitResult(ev.summary).summary}`, true);
          finishWith({ kind: 'result', ok: true, text: ev.summary });
          break;
        case 'error':
          narrate(`Yapamadım. ${explainError(ev.message).summary}`, true);
          finishWith({ kind: 'result', ok: false, text: ev.message });
          break;
        case 'log':
          if (ev.level !== 'debug') push({ kind: 'note', text: ev.message });
          break;
        default:
          break;
      }
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [push, setFeed, finishWith, refresh]);

  // ---------------------------------------------------------------- eylemler

  const start = async () => {
    const text = goal.trim();
    if (!text || busy) return;
    setGoal('');
    let chatId = activeId;
    if (!chatId || !chats.some((c) => c.id === chatId)) {
      chatId = newChatId();
      const chat: Chat = {
        id: chatId,
        title: text,
        updatedAt: Date.now(),
        feed: [],
      };
      setChats((prev) => [chat, ...prev]);
      setActiveId(chatId);
    } else {
      // Son kullanılan sohbet listenin başına çıkar.
      const id = chatId;
      setChats((prev) => {
        const c = prev.find((x) => x.id === id);
        return c ? [c, ...prev.filter((x) => x.id !== id)] : prev;
      });
    }
    runChatId.current = chatId;
    setRunStartedAt(Date.now());
    setLastEventAt(Date.now());
    setNow(Date.now());
    push({ kind: 'goal', text });
    setStarting(true);
    try {
      await invoke<string>('agent_start_goal', { goal: text });
    } catch (e) {
      // Görev hataları "error" olayıyla akışa zaten düşer. Komut başlamadan
      // reddedildiyse (ör. başka görev çalışıyor) sonucu burada göster.
      setFeed((prev) => {
        const last = prev[prev.length - 1];
        if (last && last.kind === 'result') return prev;
        return [...prev, { id: nextId++, kind: 'result', ok: false, text: String(e) }];
      });
    } finally {
      setStarting(false);
      void refresh();
    }
  };

  const stop = async () => {
    try {
      await invoke('agent_trigger_kill', { source: 'ui' });
    } finally {
      void refresh();
    }
  };

  const resume = async () => {
    await invoke('agent_reset_kill');
    setSnap((prev) => ({ ...prev, kill_active: false }));
    void refresh();
  };

  const decide = async (c: Consent, decision: ConsentDecision) => {
    setConsents((prev) => prev.filter((x) => x.requestId !== c.requestId));
    try {
      await invoke('agent_resolve_consent', {
        requestId: c.requestId,
        decision,
      });
    } catch (e) {
      push({ kind: 'note', text: `Onay iletilemedi: ${String(e)}` });
    }
  };

  const testVoice = () =>
    void say(
      'Merhaba, ben T-Agent. Ne yaptığımı size böyle sesli anlatacağım.',
      voicePrefs,
    );

  const saveSettings = async (next: RuntimeSettings) => {
    setSettings(next);
    try {
      await invoke('agent_set_settings', { settings: next });
    } catch (e) {
      setNotice(`Ayar kaydedilemedi: ${String(e)}`);
    }
  };

  const togglePermission = async (cap: Capability, enabled: boolean) => {
    try {
      const g = await invoke<Grant>('agent_set_permission', {
        capability: cap,
        enabled,
        remember: true,
      });
      setGrants((prev) => prev.map((x) => (x.capability === cap ? g : x)));
    } catch (e) {
      setNotice(`İzin değiştirilemedi: ${String(e)}`);
    }
  };

  useEffect(() => {
    localStorage.setItem('tagent.advanced', advanced ? '1' : '0');
  }, [advanced]);

  // Yerel konumlandırıcı durumu: ayarlar açıkken okunur, indirme sürerken saniyede bir.
  useEffect(() => {
    if (!showSettings) return;
    let alive = true;
    const poll = async () => {
      try {
        const st = await invoke<LocalModelStatus>('local_model_status');
        if (alive) setLocalModel(st);
      } catch {
        /* eski çekirdek: bölüm gizli kalır */
      }
    };
    void poll();
    const id = window.setInterval(poll, 1000);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [showSettings]);

  const downloadLocalModel = async () => {
    setLocalModel((m) => (m ? { ...m, downloading: true, progress: 0, error: null } : m));
    try {
      await invoke('local_model_download');
    } catch (e) {
      setNotice(`Model indirilemedi: ${String(e)}`);
    }
  };

  const finishOnboarding = () => {
    localStorage.setItem('tagent.onboarded', '1');
    setOnboardStep(null);
  };

  const allowAll = async () => {
    for (const cap of CAPABILITIES) {
      if (!grants.find((x) => x.capability === cap)?.enabled) await togglePermission(cap, true);
    }
  };

  const newChat = () => {
    setActiveId(null);
    setGoal('');
    if (window.innerWidth < 760) setSidebarOpen(false);
    goalInput.current?.focus();
  };

  const openChat = (id: string) => {
    setActiveId(id);
    if (window.innerWidth < 760) setSidebarOpen(false);
  };

  const deleteChat = (id: string) => {
    if (busy && runChatId.current === id) return;
    setChats((prev) => prev.filter((c) => c.id !== id));
    if (activeId === id) setActiveId(null);
  };

  // Kutu, içeriğe göre en fazla ~6 satıra kadar büyür.
  useEffect(() => {
    const el = goalInput.current;
    if (!el) return;
    el.style.height = 'auto';
    el.style.height = `${Math.min(el.scrollHeight, 168)}px`;
  }, [goal]);

  const consent = consents[0];

  // Görev kutusu: boş ekranda ortada (Perplexity gibi), sohbet varken en altta.
  const matches = showAllQuick ? SUGGESTIONS.filter((x) => x.fast) : suggestFor(goal);
  const suggestOpen = !busy && suggestFocus && matches.length > 0;
  const pick = (text: string) => {
    setGoal(text);
    setShowAllQuick(false);
    setSuggestIdx(-1);
    goalInput.current?.focus();
  };

  const composer = (
    <>
      <div className="suggest-wrap">
        <div className={`pill ${busy ? 'disabled' : ''} ${suggestOpen ? 'open' : ''}`}>
          <textarea
            ref={goalInput}
            rows={1}
            aria-label="Görev"
            role="combobox"
            aria-expanded={suggestOpen}
            aria-controls="suggest-list"
            aria-activedescendant={suggestOpen && suggestIdx >= 0 ? `sg-${suggestIdx}` : undefined}
            placeholder={busy ? 'Görev sürüyor…' : 'Bir şey yazın…'}
            value={goal}
            onFocus={() => setSuggestFocus(true)}
            onBlur={() => setTimeout(() => setSuggestFocus(false), 120)}
            onChange={(e) => {
              setGoal(e.target.value);
              setShowAllQuick(false);
              setSuggestIdx(-1);
            }}
            onKeyDown={(e) => {
              if (suggestOpen && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
                e.preventDefault();
                const n = matches.length;
                setSuggestIdx((i) => (e.key === 'ArrowDown' ? (i + 1) % n : (i - 1 + n) % n));
                return;
              }
              if (suggestOpen && e.key === 'Escape') {
                setSuggestFocus(false);
                return;
              }
              if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault();
                if (suggestOpen && suggestIdx >= 0) pick(matches[suggestIdx].text);
                else void start();
              }
            }}
            disabled={busy}
          />
          <Tooltip content="Başlat (Enter)" relationship="label">
            <Button
              className="send"
              appearance="primary"
              shape="circular"
              size="large"
              icon={<ArrowUp24Filled />}
              onClick={start}
              disabled={busy || !goal.trim()}
            />
          </Tooltip>
        </div>
        {suggestOpen && (
          <ul className="suggest" id="suggest-list" role="listbox" aria-label="Öneriler">
            {matches.map((m, i) => (
              <li
                key={m.text}
                id={`sg-${i}`}
                role="option"
                aria-selected={i === suggestIdx}
                className={`suggest-item ${i === suggestIdx ? 'active' : ''}`}
                style={{ animationDelay: `${i * 28}ms` }}
                onMouseDown={(e) => {
                  e.preventDefault();
                  pick(m.text);
                }}
                onMouseEnter={() => setSuggestIdx(i)}
              >
                {m.fast ? <Flash20Regular aria-hidden /> : <Sparkle20Regular aria-hidden />}
                <span className="suggest-text">{m.text}</span>
                {m.fast && <span className="suggest-tag">anında</span>}
              </li>
            ))}
          </ul>
        )}
      </div>
      <p className="composer-hint">
        Önemli adımlardan önce size sorarım. Durdurmak için: <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+
        <kbd>Shift</kbd>+<kbd>K</kbd>
      </p>
    </>
  );

  // ---------------------------------------------------------------- arayüz

  return (
    <FluentProvider theme={themeFor(dark, voicePrefs.elder)}>
      <div
        className={`app ${dark ? 'dark' : 'light'} ${voicePrefs.elder ? 'elder' : ''} ${sidebarOpen ? 'with-sidebar' : ''}`}
      >
        <nav className="sidebar" aria-label="Görevler" hidden={!sidebarOpen}>
          <div className="sidebar-top">
            <div className="brand">
              <img src="/favicon.svg" alt="" width={26} height={26} />
              <span className="brand-name">T-Agent</span>
            </div>
            <Tooltip content="Görev listesini gizle" relationship="label">
              <Button
                appearance="subtle"
                icon={<Navigation24Regular />}
                onClick={() => setSidebarOpen(false)}
              />
            </Tooltip>
          </div>
          <Button
            className="new-chat"
            appearance="primary"
            icon={<Add20Regular />}
            onClick={newChat}
          >
            Yeni görev
          </Button>

          <div className="chat-list">
            {chats.length === 0 && (
              <p className="chat-empty">Verdiğiniz görevler burada listelenir.</p>
            )}
            {chats.map((c, i) => {
              const label = dayLabel(c.updatedAt);
              const showLabel = i === 0 || dayLabel(chats[i - 1].updatedAt) !== label;
              const running = busy && runChatId.current === c.id;
              return (
                <div key={c.id}>
                  {showLabel && <div className="chat-group">{label}</div>}
                  <div className={`chat-item ${c.id === activeId ? 'active' : ''}`}>
                    <button
                      className="chat-open"
                      aria-current={c.id === activeId ? 'page' : undefined}
                      onClick={() => openChat(c.id)}
                      title={c.title}
                    >
                      {running && <Orb mode={orbModeFor(snap.state)} size={18} className="chat-spin" />}
                      <span className="chat-title">{c.title}</span>
                    </button>
                    {!running && (
                      <Tooltip content="Bu görevi listeden sil" relationship="label">
                        <Button
                          className="chat-delete"
                          size="small"
                          appearance="transparent"
                          icon={<Delete16Regular />}
                          onClick={() => deleteChat(c.id)}
                        />
                      </Tooltip>
                    )}
                  </div>
                </div>
              );
            })}
          </div>

          <Button
            className="sidebar-settings"
            appearance="subtle"
            icon={<Settings20Regular />}
            onClick={() => setShowSettings(true)}
          >
            Ayarlar
          </Button>
        </nav>
        {sidebarOpen && <div className="scrim" onClick={() => setSidebarOpen(false)} />}

        <div className="main">
          <div className={`ambient ${busy ? 'paused' : ''}`} aria-hidden>
            <span />
            <span />
            <span />
          </div>
          <header className="topbar">
            {!sidebarOpen && (
              <>
                <Tooltip content="Görev listesini göster" relationship="label">
                  <Button
                    appearance="subtle"
                    icon={<Navigation24Regular />}
                    onClick={() => setSidebarOpen(true)}
                  />
                </Tooltip>
                <Tooltip content="Yeni görev" relationship="label">
                  <Button appearance="subtle" icon={<Compose20Regular />} onClick={newChat} />
                </Tooltip>
              </>
            )}
            <div className="spacer" />
            <span className="status" aria-live="polite">
              {snap.state !== 'idle' && (
                <>
                  {busy && <Orb mode={orbModeFor(snap.state)} size={20} />}
                  {STATE_LABELS[snap.state] ?? snap.state}
                </>
              )}
            </span>
            {busy && !viewingRun && (
              <Tooltip content="Kısayol: Ctrl+Alt+Shift+K" relationship="description">
                <Button className="stop" icon={<Stop24Filled />} onClick={stop}>
                  Durdur
                </Button>
              </Tooltip>
            )}
            {snap.kill_active && !busy && (
              <Button icon={<Play24Filled />} onClick={resume}>
                Devam et
              </Button>
            )}
          </header>

          <main className="feed">
            <div className="column">
              {hasKey === false && (
                <MessageBar intent="warning" className="banner">
                  <MessageBarBody>
                    <MessageBarTitle>Yapay zekâ bağlantısı yok</MessageBarTitle>
                    Bu kurulumda yapay zekâ anahtarı bulunmuyor. Uygulamanın güncel sürümünü
                    indirin. Hızlı komutlar yine de çalışır.
                  </MessageBarBody>
                </MessageBar>
              )}

              {feed.length === 0 ? (
                <div className="empty">
                  <p className="greet">{dayPart(new Date().getHours()).greet}</p>
                  <h1 className="ask">{dayPart(new Date().getHours()).title}</h1>
                  <div className="home-composer">{composer}</div>
                  <div className="examples" role="group" aria-label="Örnek görevler">
                    {HOME_CHIPS.map((ex) => (
                      <button key={ex} className="example" onClick={() => pick(ex)}>
                        {ex}
                      </button>
                    ))}
                  </div>
                  <button
                    className="quick-link"
                    onClick={() => {
                      setShowAllQuick(true);
                      goalInput.current?.focus();
                    }}
                  >
                    <Flash20Regular aria-hidden /> Hazır komutlar
                  </button>
                </div>
              ) : (
                <ol className="items">
                  {feed
                    // Çalışan adım, alttaki "şu an" kartında büyük gösterilir.
                    .filter((it) => !(viewingRun && it.kind === 'step' && it.status === 'running'))
                    .map((it) => (
                      <FeedRow key={it.id} item={it} />
                    ))}
                </ol>
              )}
              {viewingRun && (
                <LiveCard
                  feed={feed}
                  state={snap.state}
                  elapsedMs={runStartedAt ? now - runStartedAt : 0}
                  quietMs={lastEventAt ? now - lastEventAt : 0}
                  onStop={stop}
                />
              )}
              {/* "Şu an" kartından sonra: kaydırınca son not kartın altında kalmaz. */}
              <div ref={feedEnd} />
            </div>
          </main>

          {feed.length > 0 && (
            <footer className="composer">
              <div className="column">{composer}</div>
            </footer>
          )}
        </div>
      </div>

      <OverlayDrawer
        position="end"
        size="medium"
        open={showSettings}
        onOpenChange={(_, d) => setShowSettings(d.open)}
      >
        <DrawerHeader>
          <DrawerHeaderTitle
            action={
              <Button
                appearance="subtle"
                aria-label="Kapat"
                icon={<Dismiss24Regular />}
                onClick={() => setShowSettings(false)}
              />
            }
          >
            Ayarlar
          </DrawerHeaderTitle>
        </DrawerHeader>
        <DrawerBody className="settings">
          {notice && (
            <MessageBar intent={notice.includes('kaydedildi') ? 'success' : 'error'}>
              <MessageBarBody>{notice}</MessageBarBody>
            </MessageBar>
          )}

          <TabList
            className="settings-mode"
            selectedValue={advanced ? 'advanced' : 'simple'}
            onTabSelect={(_, d) => setAdvanced(d.value === 'advanced')}
            aria-label="Ayar görünümü"
          >
            <Tab value="simple">Sade</Tab>
            <Tab value="advanced">Gelişmiş</Tab>
          </TabList>
          <p className="hint">
            {advanced
              ? 'Tüm ayarlar görünüyor: deneysel özellikler ve kayıtlar.'
              : 'Yalnızca gerekli ayarlar görünüyor. Deneysel özellikler için Gelişmiş’e geçin.'}
          </p>

          {settings && !advanced && (
            <section>
              <h2>Genel</h2>
              <Switch
                className="switch"
                checked={settings.fast_path}
                onChange={(_, d) => void saveSettings({ ...settings, fast_path: d.checked })}
                label="Basit komutları yapay zekâya sormadan hemen yap (ör. “Not Defteri'ni aç”, “sesi kıs”)"
              />
              <Switch
                className="switch"
                checked={settings.verify_completion}
                onChange={(_, d) => void saveSettings({ ...settings, verify_completion: d.checked })}
                label="Bitti demeden önce sonucu ekranda kontrol et (önerilen)"
              />
            </section>
          )}

          {settings && advanced && (
            <section>
              <h2>Yapay zekâ</h2>
              <p className="hint">
                Model: Qwen3-VL-30B (yanıt vermezse Qwen3.8-Flash-Next). Servis: EVREN. Tüm
                kurulumlarda aynıdır, değiştirilemez.
              </p>
              <Switch
                className="switch"
                checked={settings.fast_path}
                onChange={(_, d) => void saveSettings({ ...settings, fast_path: d.checked })}
                label="Basit komutları modele sormadan hemen yap (ör. “Not Defteri'ni aç”, “sesi kıs”)"
              />
              <Switch
                className="switch"
                checked={settings.thinking}
                onChange={(_, d) => void saveSettings({ ...settings, thinking: d.checked })}
                label="Düşünme modu: daha isabetli, daha yavaş"
              />
              <Switch
                className="switch"
                checked={settings.verify_completion}
                onChange={(_, d) =>
                  void saveSettings({
                    ...settings,
                    verify_completion: d.checked,
                  })
                }
                label="Bitti demeden önce sonucu ekranda doğrula (önerilen)"
              />
              <Switch
                className="switch"
                checked={settings.set_of_marks}
                onChange={(_, d) => void saveSettings({ ...settings, set_of_marks: d.checked })}
                label="Ekran görüntüsündeki öğeleri numaralandır (Set-of-Marks, deneysel)"
              />
            </section>
          )}

          {settings && advanced && localModel && (
            <section>
              <h2>Yerel konumlandırıcı (deneysel)</h2>
              <p className="hint">
                Nereye tıklanacağını bu bilgisayarda çalışan küçük bir model bulur (GoClick-TR). İnternete
                ekran görüntüsü göndermez, tıklama başına yaklaşık 1 saniye sürer.
              </p>
              {!localModel.installed && !localModel.downloading && (
                <div className="row">
                  <Button appearance="primary" onClick={() => void downloadLocalModel()}>
                    Modeli indir ({localModel.size_mb} MB)
                  </Button>
                </div>
              )}
              {localModel.downloading && (
                <>
                  <ProgressBar value={localModel.progress} thickness="large" aria-label="Model indiriliyor" />
                  <p className="hint">İndiriliyor: %{Math.round(localModel.progress * 100)}</p>
                </>
              )}
              {localModel.installed && !localModel.loaded && !localModel.error && (
                <p className="hint">Model yükleniyor…</p>
              )}
              {localModel.error && (
                <MessageBar intent="error">
                  <MessageBarBody>{localModel.error}</MessageBarBody>
                </MessageBar>
              )}
              <Switch
                className="switch"
                disabled={!localModel.loaded}
                checked={settings.local_grounder && localModel.loaded}
                onChange={(_, d) => void saveSettings({ ...settings, local_grounder: d.checked })}
                label="Tıklanacak yeri yerel modele sor"
              />
            </section>
          )}

          <section>
            <h2>Görünüm ve ses</h2>
            <Switch
              className="switch"
              checked={voicePrefs.elder}
              onChange={(_, d) => setVoicePrefs({ ...voicePrefs, elder: d.checked })}
              label="Yaşlı modu: yazılar büyük, ekran sade"
            />
            <Switch
              className="switch"
              checked={voicePrefs.handsFree}
              onChange={(_, d) => {
                if (!d.checked) stopSpeaking();
                setVoicePrefs({ ...voicePrefs, handsFree: d.checked });
              }}
              label="Eller serbest: yaptığım her adımı, sorularımı ve sonucu sesli söylerim"
            />
            <div className="row">
              <Button icon={<Speaker216Regular />} onClick={testVoice}>
                Sesi dene
              </Button>
            </div>
          </section>

          <section>
            <div className="row between">
              <h2>İzinler</h2>
              <Button
                size="small"
                appearance="subtle"
                icon={<ShieldCheckmark20Regular />}
                onClick={() => void allowAll()}
                disabled={grants.length > 0 && grants.every((g) => g.enabled)}
              >
                Hepsine izin ver
              </Button>
            </div>
            <p className="hint">
              Kapalı olan izinler görev sırasında size sorulur. İzin verseniz de silme, gönderme ve
              ödeme gibi önemli adımlardan önce yine sorarım.
            </p>
            <ul className="perms">
              {CAPABILITIES.map((cap) => {
                const g = grants.find((x) => x.capability === cap);
                return (
                  <li key={cap} className="perm">
                    <span className="perm-icon" aria-hidden>
                      {CAP_ICONS[cap]}
                    </span>
                    <span className="perm-text">
                      <span>{CAP_LABELS[cap]}</span>
                      <Caption1 className="hint">{CAP_HINTS[cap]}</Caption1>
                    </span>
                    <Switch
                      aria-label={CAP_LABELS[cap]}
                      checked={g?.enabled ?? false}
                      onChange={(_, d) => void togglePermission(cap, d.checked)}
                    />
                  </li>
                );
              })}
            </ul>
          </section>

          {!advanced && (
            <section>
              <h2>Acil durdurma</h2>
              <p className="hint">
                Görevi her an durdurabilirsiniz: üstteki <strong>Durdur</strong> düğmesi ya da her
                yerde çalışan <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>K</kbd> kısayolu.
              </p>
            </section>
          )}

          {advanced && (
          <section>
            <h2>Bugünkü kullanım</h2>
            <p className="usage">
              {budget ? (
                <>
                  <strong>{budget.daily_tokens.toLocaleString('tr-TR')}</strong> token
                </>
              ) : (
                '…'
              )}
            </p>
            <p className="hint">
              Acil durdurma her yerde çalışır: <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Shift</kbd>+
              <kbd>K</kbd>
            </p>
          </section>
          )}

          {advanced && (
          <section>
            <div className="row between">
              <h2>Kayıtlar</h2>
              <Button
                size="small"
                appearance="subtle"
                icon={<ArrowClockwise16Regular />}
                onClick={loadAudit}
              >
                Yenile
              </Button>
            </div>
            <ul className="audit">
              {audit.length === 0 && <li className="hint">Henüz kayıt yok.</li>}
              {[...audit].reverse().map((e, i) => (
                <li key={`${e.ts_ms}-${i}`}>
                  <span className="audit-time">
                    {new Date(e.ts_ms).toLocaleTimeString('tr-TR')}
                  </span>
                  <span className="audit-main">
                    <span className="mono">{e.event}</span>{' '}
                    <span className={`outcome outcome-${e.outcome}`}>{e.outcome}</span>
                    {e.detail && <span className="hint audit-detail">{e.detail}</span>}
                  </span>
                </li>
              ))}
            </ul>
          </section>
          )}
        </DrawerBody>
      </OverlayDrawer>

      <Dialog open={!!consent} modalType="alert">
        <DialogSurface className="consent">
          {consent && (
            <DialogBody>
              <DialogTitle>{consent.title}</DialogTitle>
              <DialogContent>
                <Badge
                  appearance="tint"
                  shape="rounded"
                  color={
                    consent.risk === 'high'
                      ? 'danger'
                      : consent.risk === 'medium'
                        ? 'warning'
                        : 'informative'
                  }
                >
                  {RISK_LABELS[consent.risk]}
                </Badge>
                <p className="pre consent-body">{consent.body}</p>
                {consent.screenshot && (
                  <img
                    className="shot"
                    src={`data:image/png;base64,${consent.screenshot}`}
                    alt="Eylemden önceki ekran görüntüsü"
                  />
                )}
              </DialogContent>
              <DialogActions fluid className="consent-actions">
                <Button size="large" onClick={() => decide(consent, 'reject')}>
                  Vazgeç
                </Button>
                <Button
                  size="large"
                  appearance="primary"
                  onClick={() => decide(consent, 'approve')}
                >
                  İzin ver
                </Button>
              </DialogActions>
              <div className="consent-more">
                {/* Mesaj yazıldıysa olduğu gibi bırakıp görevi bitirir; gönderme kullanıcıda kalır. */}
                {/mesaj|gönder/i.test(`${consent.title} ${consent.body}`) && (
                  <button
                    className="link-btn"
                    onClick={() => {
                      void decide(consent, 'reject').then(stop);
                    }}
                  >
                    Taslak bırak, ben göndereyim
                  </button>
                )}
                {consent.allowAlways && (
                  <button className="link-btn" onClick={() => decide(consent, 'approve_always')}>
                    Bu iş için her zaman izin ver
                  </button>
                )}
              </div>
            </DialogBody>
          )}
        </DialogSurface>
      </Dialog>

      <Dialog
        open={onboardStep !== null && !consent}
        onOpenChange={(_, d) => {
          if (!d.open) finishOnboarding();
        }}
      >
        <DialogSurface className="onboarding">
          <DialogBody>
            <DialogTitle>
              {onboardStep === 0 && 'T-Agent’a hoş geldiniz'}
              {onboardStep === 1 && 'İzinler'}
            </DialogTitle>
            <DialogContent>
              <p className="onb-step" aria-live="polite">
                Adım {(onboardStep ?? 0) + 1} / 2
              </p>
              {onboardStep === 0 && (
                <ul className="onb-points">
                  <li>
                    <TextEditStyle24Regular aria-hidden /> Ne yapmamı istediğinizi kendi cümlelerinizle
                    yazın. Ekrana bakıp işi adım adım yaparım.
                  </li>
                  <li>
                    <Cursor20Filled aria-hidden /> Ne yaptığımı ekranda mavi imleçle gösteririm.
                  </li>
                  <li>
                    <ShieldCheckmark20Regular aria-hidden /> Silme, gönderme, ödeme gibi önemli
                    adımlardan önce size sorarım. Banka ve ödeme sayfalarında işlem yapmam.
                  </li>
                  <li>
                    <Stop24Filled aria-hidden /> Her an durdurabilirsiniz: <kbd>Ctrl</kbd>+
                    <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>K</kbd>
                  </li>
                </ul>
              )}
              {onboardStep === 0 && (
                <Switch
                  className="switch onb-elder"
                  checked={voicePrefs.elder}
                  onChange={(_, d) => setVoicePrefs({ ...voicePrefs, elder: d.checked })}
                  label="Yazılar büyük olsun (yaşlı modu). Sonra Ayarlar’dan değiştirebilirsiniz."
                />
              )}
              {onboardStep === 1 && (
                <div>
                  <p className="hint">
                    Hangi işleri sormadan yapabileceğimi seçin. Kapalı bırakılanlar görev sırasında
                    sorulur. Önemli adımlardan önce her zaman yine sorarım.
                  </p>
                  <Button
                    appearance="primary"
                    icon={<ShieldCheckmark20Regular />}
                    onClick={() => void allowAll()}
                    disabled={grants.length > 0 && grants.every((g) => g.enabled)}
                  >
                    Hepsine izin ver
                  </Button>
                  <ul className="perms onb-perms">
                    {CAPABILITIES.map((cap) => {
                      const g = grants.find((x) => x.capability === cap);
                      return (
                        <li key={cap} className="perm">
                          <span className="perm-icon" aria-hidden>
                            {CAP_ICONS[cap]}
                          </span>
                          <span className="perm-text">
                            <span>{CAP_LABELS[cap]}</span>
                          </span>
                          <Switch
                            aria-label={CAP_LABELS[cap]}
                            checked={g?.enabled ?? false}
                            onChange={(_, d) => void togglePermission(cap, d.checked)}
                          />
                        </li>
                      );
                    })}
                  </ul>
                </div>
              )}
            </DialogContent>
            <DialogActions>
              {onboardStep === 0 ? (
                <Button appearance="subtle" onClick={finishOnboarding}>
                  Atla
                </Button>
              ) : (
                <Button onClick={() => setOnboardStep((onboardStep ?? 1) - 1)}>Geri</Button>
              )}
              {onboardStep === 1 ? (
                <Button appearance="primary" onClick={finishOnboarding}>
                  Başlayalım
                </Button>
              ) : (
                <Button appearance="primary" onClick={() => setOnboardStep((onboardStep ?? 0) + 1)}>
                  Sonraki
                </Button>
              )}
            </DialogActions>
          </DialogBody>
        </DialogSurface>
      </Dialog>
    </FluentProvider>
  );
}

function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(total / 60);
  const sec = total % 60;
  return m > 0 ? `${m} dk ${sec.toString().padStart(2, '0')} sn` : `${sec} sn`;
}

/** Görev sürerken ekranın altında duran "şu an" kartı: ne yapıldığı, ne
 *  kadar sürdüğü ve büyük bir Durdur düğmesi. */
function LiveCard(props: {
  feed: FeedItem[];
  state: AgentState;
  elapsedMs: number;
  quietMs: number;
  onStop: () => void;
}) {
  // Son görevin adımları (son "goal" öğesinden sonrası).
  let from = 0;
  props.feed.forEach((it, i) => {
    if (it.kind === 'goal') from = i;
  });
  const steps = props.feed.slice(from).filter((it) => it.kind === 'step');
  const running = [...steps].reverse().find((it) => it.status === 'running');
  const doneCount = steps.filter((it) => it.status === 'done').length;
  const headline =
    running?.text ??
    (props.state === 'planning'
      ? 'Sıradaki adımı düşünüyorum'
      : props.state === 'observing'
        ? 'Ekrana bakıyorum'
        : props.state === 'awaiting_consent'
          ? 'Onayınızı bekliyorum'
          : 'Başlıyorum');
  return (
    <section className="live" aria-live="polite" aria-label="Şu an yapılan">
      <Orb mode={running ? 'acting' : orbModeFor(props.state)} size={52} className="live-orb" />
      <div className="live-body">
        <div className="live-headline" key={headline}>{headline}</div>
        <div className="live-meta">
          {STATE_LABELS[props.state]}
          <span aria-hidden> · </span>
          {formatElapsed(props.elapsedMs)}
          {doneCount > 0 && (
            <>
              <span aria-hidden> · </span>
              {doneCount} adım tamam
            </>
          )}
        </div>
        {props.quietMs > 45_000 && (props.state === 'planning' || props.state === 'observing') && (
          <div className="live-slow">
            Yapay zekâ servisi bu sefer yavaş yanıt veriyor; beklemeye devam ediyorum. Uzun sürerse
            durdurup birkaç dakika sonra tekrar deneyebilirsiniz.
          </div>
        )}
      </div>
      <Tooltip content="Kısayol: Ctrl+Alt+Shift+K" relationship="description">
        <Button
          className="stop live-stop"
          size="large"
          icon={<Stop24Filled />}
          onClick={props.onStop}
        >
          Durdur
        </Button>
      </Tooltip>
    </section>
  );
}

/** Teknik sağlayıcı hatalarını kullanıcının anlayacağı bir cümleye çevirir;
 *  ham hata metni ayrıntı olarak kalır. */
function explainError(text: string): { summary: string; detail?: string } {
  const t = text.toLowerCase();
  const say = (summary: string) => ({ summary, detail: text });
  if (t.includes('429') || t.includes('too many requests') || t.includes('istek limiti'))
    return say(
      'Yapay zekâ servisi şu an çok yoğun ya da günlük kullanım sınırı doldu (her gece 03.00’te yenilenir). Birkaç dakika bekleyip görevi tekrar başlatın.',
    );
  if (
    t.includes('503') ||
    t.includes('502') ||
    t.includes('504') ||
    t.includes('overloaded') ||
    t.includes('service unavailable') ||
    t.includes('temporarily unavailable')
  )
    return say(
      'Yapay zekâ servisi şu an geçici olarak hizmet veremiyor. Bu bilgisayarınızdan kaynaklanmıyor; birkaç dakika sonra tekrar deneyin.',
    );
  if (
    t.includes('401') ||
    t.includes('403') ||
    t.includes('unauthorized') ||
    t.includes('api anahtar')
  )
    return say('Yapay zekâ servisi bu kurulumun anahtarını kabul etmedi. Uygulamanın güncel sürümünü indirin.');
  if (
    t.includes('timed out') ||
    t.includes('timeout') ||
    t.includes('zaman aşımı') ||
    t.includes('bağlan')
  )
    return say(
      'Yapay zekâ servisine bağlanılamadı. İnternet bağlantınızı kontrol edip tekrar deneyin.',
    );
  return { summary: text };
}

/** Sonuç metnindeki doğrulama kanıtını ve uyarıyı ayırır. */
function splitResult(text: string): {
  summary: string;
  evidence?: string;
  warning?: string;
} {
  const verified = text.match(/^(.*?)\s*\(Doğrulandı:\s*([\s\S]*)\)\s*$/);
  if (verified) return { summary: verified[1], evidence: verified[2] };
  const warned = text.match(/^(.*?)\s*\(UYARI:\s*([\s\S]*)\)\s*$/);
  if (warned) return { summary: warned[1], warning: warned[2] };
  return { summary: text };
}

function StepIcon({ status }: { status: StepStatus }) {
  switch (status) {
    case 'done':
      return <CheckmarkCircle20Filled className="ic-done" />;
    case 'running':
      return <Cursor20Filled className="ic-running" />;
    case 'pending':
      return <Circle20Regular className="ic-muted" />;
    case 'skipped':
      return <SubtractCircle20Regular className="ic-muted" />;
    default:
      return <DismissCircle20Filled className="ic-failed" />;
  }
}

const STEP_SR: Record<StepStatus, string> = {
  pending: 'Bekliyor',
  running: 'Yapılıyor',
  done: 'Tamamlandı',
  failed: 'Başarısız',
  blocked: 'Engellendi',
  skipped: 'Atlandı',
};

function FeedRow({ item }: { item: FeedItem }) {
  switch (item.kind) {
    case 'goal':
      return <li className="item goal">{item.text}</li>;
    case 'thought':
      return <li className="item thought">{item.text}</li>;
    case 'step': {
      const showDetail = item.detail && item.status !== 'done' && item.status !== 'running';
      return (
        <li className={`item step step-${item.status}`}>
          <span className="mark">
            <StepIcon status={item.status} />
            <span className="sr">{STEP_SR[item.status]}: </span>
          </span>
          <span className="step-text">
            {item.text}
            {showDetail && <span className="step-detail">{item.detail}</span>}
          </span>
        </li>
      );
    }
    case 'result': {
      const r: {
        summary: string;
        evidence?: string;
        warning?: string;
        detail?: string;
      } = item.ok ? splitResult(item.text) : explainError(item.text);
      const intent = !item.ok ? 'error' : r.warning ? 'warning' : 'success';
      const title = !item.ok
        ? 'Yapamadım'
        : r.warning
          ? 'Bitti, ama ekrandan kontrol edin'
          : 'Bitti';
      return (
        <li className="item result">
          <MessageBar intent={intent} layout="multiline">
            <MessageBarBody>
              <MessageBarTitle>{title}</MessageBarTitle>
              <span className="result-summary">{r.summary}</span>
              {r.evidence && <span className="result-extra">Ekranda doğruladım: {r.evidence}</span>}
              {r.warning && <span className="result-extra">{r.warning}</span>}
              {r.detail && <span className="result-extra mono">Ayrıntı: {r.detail}</span>}
              {'speechSynthesis' in window && (
                <Button
                  className="speak"
                  size="small"
                  appearance="subtle"
                  icon={<Speaker216Regular />}
                  onClick={() => speak(`${title}. ${r.summary}`)}
                >
                  Sesli oku
                </Button>
              )}
            </MessageBarBody>
          </MessageBar>
        </li>
      );
    }
    case 'note':
      return <li className="item note">{item.text}</li>;
  }
}

function describeAction(action: Action): string {
  switch (action.type) {
    case 'click':
      return `(${action.x.toFixed(0)}, ${action.y.toFixed(0)}) konumuna tıkla`;
    case 'double_click':
      return `(${action.x.toFixed(0)}, ${action.y.toFixed(0)}) konumuna çift tıkla`;
    case 'right_click':
      return `(${action.x.toFixed(0)}, ${action.y.toFixed(0)}) konumuna sağ tıkla`;
    case 'move_mouse':
      return `İmleci (${action.x.toFixed(0)}, ${action.y.toFixed(0)}) konumuna taşı`;
    case 'type_text':
      return `Yaz: "${action.text.slice(0, 80)}${action.text.length > 80 ? '…' : ''}"`;
    case 'press_keys':
      return `Tuşlar: ${action.keys.join(' + ')}`;
    case 'scroll':
      return `Kaydır (${action.dy > 0 ? 'aşağı' : 'yukarı'})`;
    case 'wait':
      return `${action.ms} ms bekle`;
    case 'open_app':
      return `Uygulamayı aç: ${action.app}`;
    case 'done':
      return `Bitti: ${action.summary}`;
    case 'fail':
      return `Yapılamadı: ${action.reason}`;
  }
}
