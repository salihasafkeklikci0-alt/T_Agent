# Değişiklik Günlüğü

TÜBİTAK Bilgisayar Kullanıcısı Ajanı için belirgin değişiklikler bu dosyada
dokümante edilir.

## [Yayımlanmadı]

### Hız ve imleç (DeskDive'dan uyarlandı, arayüz değişmedi)
- Gerçek imleç hedefe 90–220 ms'lik yumuşak (ease-out) bir yolculukla gider; yapay zekâ imleci aynı süre ve yolla birlikte varır (önce ayrı 350 ms süzülme beklemesi vardı)
- Fiziksel devralma: ajan ekranı kullanırken fareyi oynatmak, tıklamak, kaydırmak ya da bir tuşa basmak ajanı anında durdurur; çift Esc görev sürerken her zaman durdurur. "Devam et" ile sürdürülür
- Eylem sonrası sabit 700 ms bekleme yerine ekran kareleri karşılaştırılır: ekran değişip durulunca hemen devam edilir, durulan kare yeniden yakalanmadan gözlemde kullanılır (ekran hiç değişmezse eskisi gibi 700 ms)
- Modele giden PNG alfasız (RGB) ve hızlı sıkıştırmayla kodlanır
- Kaynak: [lymvista/DeskDive](https://github.com/lymvista/DeskDive) (MIT OR Apache-2.0)

## [Windows 0.10.1] - 2026-12-18

### Düzeltme
- Windows: Ayarlar > Gelişmiş'te yerel konumlandırıcı bölümü görünmüyordu (Tauri komut izni eksikti)

## [0.10.0] - 2026-12-18

### Yerel konumlandırıcı (deneysel, iki uygulamada)
- Ayarlar > Gelişmiş: GoClick-TR modelini indir (593 MB, SHA-256 doğrulamalı) ve "Tıklanacak yeri yerel modele sor" anahtarı (varsayılan kapalı)
- Model GoClick-Base'ten (MIT) T-Agent için Türkçe ekranlarla ince ayarlandı; gerçek Türkçe masaüstü ekranlarında %23 → %47
- Windows: ONNX Runtime ile ~1 sn/tıklama; Android: ONNX Runtime Android, model çalışmazsa ana modelin noktası kullanılır

## [Android 0.9.1] - 2026-12-15

### Düzeltme
- Android: karanlık temada ana ekran zemini beyaz kalmıyor, başlık okunur renkte

## [0.9.0] - 2026-12-14

### Sade arayüz ("Sakin asistan")
- Ana ekran: kısa selam, tek kutu, en fazla 4 öneri; hazır komutlar ve 112 "Hazır komutlar" bağlantısında
- Yazarken öneriler; yapay zekâya sormadan yapılanlar "anında" etiketli
- Arka planda çok soluk, yavaş kayan bulutlar (görev sürerken ve animasyonlar kapalıyken durur)
- Onay: Hayır ve Evet eşit boyda; mesajda "Taslak bırak, ben göndereyim"
- Android ada: geçen süre ve dokununca son adımlar

## [0.8.0] - 2026-12-14

### Hız
- Ana model MiMo-V2.6-Pro, yedek Qwen3-VL-30B (DeepSeek'ten yaklaşık 3 kat hızlı ilk yanıt)

### Hazır komutlar
- Android: kesme işaretsiz kişi adları ("aziz adlı kişiye"), medya tuşları, site, takvim, rehber, video, yeni ayar sayfaları
- Windows: takvim, hava durumu, harita, görev yöneticisi, ekran alıntısı ve 27 yeni ayar sayfası

### Düzeltme
- Android: ada ile görev bildirimi üst üste binmiyor

## [0.7.0] - 2026-12-14

### Yapay zekâ
- Tek servis EVREN (https://evren-llmapi.ssyz.org.tr/v1); anahtar derlemede gömülü, ayar yok
- Ana model DeepSeek-V4.1-Flash, yedek MiMo-V2.6-Pro
- API anahtarı, model, yedek servis ve bulut ses ayarları kaldırıldı

## [0.6.0] - 2026-12-14

### Hareket
- Yeni adımlar ve sonuç kartı alttan yumuşakça gelir, şu anki adım değişince yazı kayarak yenilenir
- Düğmeler basınca hafifçe küçülür; "hareketi azalt" açıksa yalnızca solma kalır

## [0.5.0] - 2026-12-13

### Görünüm
- Sade, Perplexity tarzı yeni arayüz: ortada tek soru ve büyük yazı kutusu, yüksek kontrastlı yeni renkler
- Thinking Orbs: düşünürken, işlem yaparken ve onay beklerken dönen bekleme işaretinin yerine canlı küreler
- Saate göre selam ve başlık (Günaydın, İyi günler, İyi akşamlar, İyi geceler)
- Erişilebilirlik: tüm düğmeler en az 44 px, öneri haplarında 3:1 kenar, okunur pasif yazılar

## [0.4.0] - 2026-12-12

### Görünüm ve ses
- Yaşlı modu: büyük yazı (Atkinson Hyperlegible Next), sade ana ekran; normal modda Google Sans Flex
- Eller serbest: adımlar, onay soruları ve sonuç sesli okunur (onay her zaman düğmeyle)
- Doğal ses: Windows sesi, Google Gemini TTS ya da ElevenLabs (anahtar Kimlik Bilgisi Yöneticisi'nde); hata olursa Windows sesine geçer

## [0.3.6] - 2026-12-12

### Arayüz
- Yeni tasarım sistemi "İznik" (docs/design-system.md), Android ile ortak
- Atkinson Hyperlegible Next yazı tipi, daha büyük yazı ölçeği, kobalt/turkuaz renkler
- Kenar çubuğunda "Yeni görev"; yazılı "Başlat" düğmesi; "sohbet" yerine "görev"

## [0.3.5] - 2026-12-12

### Hesap Makinesi
- Daha çok cümle hızlı komut: "hesap makinesini açıp 125 çarpı 48 hesapla", "1250 bölü 5 kaç eder", "15'in yüzde 20'si"
- Planlayıcı kuralı: düğmelere tek tek tıklanmaz, işlem klavyeden tek seferde yazılır

## [0.3.4] - 2026-12-12

### Arayüz
- İlk açılış rehberi (hoş geldiniz, anahtar, izinler); "Hepsine izin ver"
- Ayarlar sade/gelişmiş olarak ayrıldı; Google Gemini anahtarı tek kutuda
- Uygulama adı her yerde T-Agent; sonuçlar için "Sesli oku"

## [0.3.3] - 2026-12-12

### Hızlı komutlar
- "Saat kaç?", "bugün günlerden ne?" bilgisayar saatinden yanıtlanır (eylem yok)
- Büyüteç: "ekranı büyüt/küçült", "büyüteci kapat"; "emoji panelini aç"
- Hızlı komutlar bütçe sınırından etkilenmez

### Yedekli sağlayıcı
- Ulaşılamayan servis (bağlantı hatası) için kalan modeller atlanıp doğrudan diğer servise geçilir; servis 3 dk sona bırakılır
- NIM istemcisi bağlantı hatalarını yalnızca bir kez yeniden dener

### Arayüz
- Erişilebilirlik: açıklama yazıları 14 px, uyarı bağlantısı kontrastı, düğme rolleri, boş ekran kaydırması

### TR-WinBench
- `quick` kategorisi 10 göreve çıktı (toplam 61); her `quick` görevinin hızlı komut olduğu test ediliyor

## [0.3.2] - 2026-12-12

### Hızlı yazma ve hesaplama
- "Not Defteri'ne 'X' yaz": Not Defteri açılır, ön plana geldiği doğrulanmadan yazılmaz (`require_foreground`)
- "Hesap makinesinde 128 x 46 hesapla": ifade yerelde değerlendirilir, Hesap Makinesi'ne yazılır ve sonuç ekranda okunarak doğrulanır
- Birden fazla iş içeren istekler modele bırakılır

### Bağlantı testi
- Ayarlar → "Bağlantıyı test et" (NVIDIA ve yedek servis): DNS, TCP, /models ve kısa sohbet isteği adım adım denenir, kopma noktası Türkçe açıklanır

### Arayüz
- Boş ekranda hızlı komut örnekleri; anahtar uyarısı Gemini ve anahtarsız hızlı komutları anlatıyor

## [0.3.1] - 2026-12-11

### Hızlı komutlar genişletildi
- Uygulamalar: Chrome, WhatsApp, Kamera, Fotoğraflar, Saat, Microsoft Store, Denetim Masası, Ekran Klavyesi, Büyüteç (izin listesine eklendi; model de `open_app` ile kullanabilir, istem `sys-prompt/1.3.0`)
- Klasörler: İndirilenler, Belgeler, Resimler, Müzik, Videolar, Geri Dönüşüm Kutusu (`shell:` hedefleri)
- Ayar sayfaları: parlaklık, uygulamalar, depolama, klavye, varsayılan uygulamalar, bilgisayar bilgileri, kamera, mikrofon, odak, hesap
- Kısayollar: ekranı kilitle, ekran alıntısı, bildirimler, pano geçmişi, tüm pencereleri küçült, açık pencereler, sonraki/önceki parça

## [0.3.0] - 2026-12-11

### Hızlı komutlar
- "Not Defteri'ni aç", "hesap makinesini açar mısın?", "ekran ayarlarını aç", "sesi kıs", "sessize al", "ekran görüntüsü al", "masaüstünü göster", "görev yöneticisini aç", "müziği duraklat" gibi tek adımlık istekler **modele sorulmadan** hemen uygulanır: NVIDIA yanıt vermese de çalışır, jeton harcamaz, saniyenin altında biter
- Eşleşme tutucudur: görev metninin tamamı bir komut olmalı; "… aç ve … yaz" gibi birden fazla iş içeren veya ekranı görmeyi gerektiren istekler modele gider. Açılıp kapanabilen özellikler ("gece ışığını aç") ayar sayfasıyla karıştırılmasın diye modele bırakılır
- Eylemler yine izin, risk ve denetim kaydından geçer; uygulamalar izin listesinden açılır. Komut listesi `agent-core/src/fastpath.rs` içindeki tablolara satır eklenerek genişletilir
- Ayarlar'dan kapatılabilir; ses ve medya tuşları eklendi
- TR-WinBench: 7 görevlik `quick` kategorisi ve `--fast-path off` ile açık/kapalı karşılaştırması

### NVIDIA kesintilerine dayanıklılık
- **Yedek modellere otomatik geçiş:** seçili model 429 / 5xx / zaman aşımı / bağlantı hatası verirse görev durmaz; Ayarlar → "NVIDIA yanıt vermezse" bölümünde işaretli modellerle (varsayılan Nemotron 3.5 Super VL, Kimi K3.1 Pro, Qwen3.5 397B) sırayla devam edilir ve adım listesine "… ile devam ediliyor" notu düşer. Geçersiz anahtar gibi kalıcı hatalar yedeğe geçirilmez
- **Yedek servis (isteğe bağlı):** NVIDIA tamamen yanıt vermezse OpenAI uyumlu başka bir servis kullanılabilir: OpenRouter, Groq veya bu bilgisayarda çalışan Ollama / LM Studio (anahtarsız, internetsiz). Anahtar Windows Kimlik Bilgisi Yöneticisi'nde saklanır; NIM'e özgü istek alanları bu servislere gönderilmez
- **Google Gemini hazır seçenek:** Ayarlar → yedek servis → "Google Gemini" (OpenAI uyumlu uç, varsayılan model `gemini-3.8-flash`); anahtar aistudio.google.com/apikey adresinden ücretsiz alınır. "Bu servisi ana servis yap" ile Gemini birincil olur, NVIDIA yedeğe geçer; NVIDIA anahtarı olmadan da görev başlar
- Bağlantı hatalarında asıl neden (DNS, TLS, zaman aşımı, bağlantı reddi) gösterilir; HTTPS denetimi yapan antivirüsler için Windows sertifika deposuna da güvenilir
- Aynı modelde bekleme kısaldı (en fazla 4 deneme, 45 sn); sonra sıradaki modele geçilir
- **Ayarlar artık kalıcı:** model ve diğer ayarlar `settings.json`'a yazılır, uygulama yeniden açılınca korunur (önceden her açılışta varsayılan modele dönülüyordu)
- Varsayılan model Nemotron 3.5 Super VL (canlı testlerde en hızlı ve en kararlı)

### Canlı test düzeltmeleri (2026-12-11 akşam)
- **Durdur artık hemen durdurur:** NVIDIA yanıt vermezken basılan Durdur, beklemedeki model çağrısını da keser (önceden çağrı bitene kadar, dakikalarca, "Başlıyorum" kartı ekranda kalıyordu)
- NVIDIA yeniden denemelerine toplam 150 sn sınır: servis yanıt vermediğinde kullanıcı 6-8 dakika sessizce beklemez, sade bir hata görür
- "Şu an" kartı 45 sn'den uzun sessizlikte NVIDIA'nın yavaş olduğunu ve durdurup sonra denenebileceğini söyler

### Arayüz
- Fluent UI 2 arayüzü yeni ayarlarla birleştirildi (doğrulama, tıklama ince ayarı, Set-of-Marks, model seçiciler)
- Görev sürerken akışın altında **"şu an" kartı**: o an yapılan adım büyük yazıyla, geçen süre, tamamlanan adım sayısı ve hemen yanında büyük Durdur düğmesi
- Sonuç kartında özet ile ekrandaki doğrulama kanıtı ayrı satırlarda; doğrulama servisine ulaşılamadıysa sarı "ekrandan kontrol edin" uyarısı
- Sonuç gelince "doğrulanıyor…" gibi geçici notlar akıştan kalkar; azaltılmış hareket tercihine uyulur
- NVIDIA servis hataları (429, 502/503/504, yetki, bağlantı) sade Türkçe bir açıklama ve ne yapılacağıyla gösterilir; ham hata metni küçük "Ayrıntı" satırında kalır

### Doğrudan API kısayolu (yol haritası O4)
- Yeni `open_app` eylemi: Not Defteri, Hesap Makinesi, Dosya Gezgini, Edge, Paint, Ayarlar, Word ve Excel, Başlat menüsü taklidi yerine `ShellExecuteW` ile doğrudan açılır; Ayarlar sayfaları `settings:<sayfa>` ile (ör. `settings:nightlight`). Model yalnızca bir anahtar verir, çalıştırılan hedef her zaman sabit izin listesinden gelir (rastgele yol, komut satırı veya URL çalıştırılamaz). Klavye izni kapsamındadır
- Sistem istemi `sys-prompt/1.2.0`

### Set-of-Marks (yol haritası O3, deneysel)
- Ayarlar'dan açılırsa, modele giden ekran görüntüsünde öğe listesindeki etkileşimli öğeler renkli çerçeve ve numarayla işaretlenir (`12` → `el-12`). Planlayıcıya numarayla öğe seçmesi söylenir; böylece koordinat tahmini yerine öğe kimliği kullanılır. Etiketler tam çözünürlükte çizilir ve küçültme oranına göre büyütülür; varsayılan olarak kapalı

### Konumlandırma (yol haritası O2/O5, deneysel)
- **Tıklama ince ayarı:** Ayarlar'dan açılırsa, öğe kimliği verilmemiş tıklamalarda (`click`, `double_click`, `right_click`) adımın amacı ve ekran görüntüsü küçük bir görsel modele (varsayılan `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning`) gönderilir ve dönen nokta planlayıcının tahmini yerine kullanılır. Model hedefi bulamazsa, ekran dışı bir nokta verirse veya servis hata dönerse planlayıcının noktası korunur; her sonuç denetim kaydına `ground.result` olarak yazılır
- Konumlandırıcı çıktısı esnek ayrıştırılır: `{x,y}`, `point`, `coordinate`, `bbox`/`box`, 0–1 normalize koordinatlar
- Nano Omni, doğrulayıcı model önerileri arasına eklendi; varsayılan olarak kapalı

### Değerlendirme (TR-WinBench)
- Yeni `agent-bench` crate'i ve `tr-winbench` çalıştırıcısı: 51 Türkçe Windows görevi (Not Defteri, dosya işlemleri, Hesap Makinesi, Ayarlar, Edge, çok uygulamalı, güvenlik), her biri otomatik doğrulayıcılı
- Başarı oranı, **yanlış başarı** (ajan bitti dedi ama iş yapılmadı), tur, süre, token ve maliyet ölçülür; `results.jsonl` + `summary.md` (model/kategori tabloları)
- Dosya işlemleri `Belgeler\TR-WinBench` kum havuzuyla sınırlı; uygulama kapatma yalnızca `--allow-kill` ile
- MSI iş akışı `TR-WinBench` adlı ikinci bir artifact (tr-winbench.exe + görev dosyası) üretir

### Güvenilirlik (canlı test bulguları B9-B15)
- **Sonuç doğrulama:** `done` geldiğinde ekran yeniden yakalanır ve ayrı bir doğrulayıcı çağrısı (`{"verified","evidence","missing"}`) sonucu kontrol eder. Kanıt yoksa ret gerekçesi modele iletilir ve döngü sürer; 3. doğrulanamayan `done`da görev başarısız biter. Ayarlar'dan kapatılabilir, ayrı doğrulayıcı model seçilebilir
- **Sağlam JSON ayrıştırma:** art arda gelen JSON nesneleri (`{…}{…}`), ayrı `thought`/`steps` nesneleri, tek adım veya çıplak eylem çıktıları çözülür; çözülemezse model hatası bildirilerek bir kez daha sorulur
- **Klavye girdisi:** tuşlar tarama kodu ve genişletilmiş tuş bayrağıyla `SendInput` üzerinden gönderilir (UWP yalnızca yedek); tıklamanın ardından yazmadan önce 250 ms beklenir ve tıklanan pencere ön planda değilse öne alınır; yazmadan önce/sonra odaktaki alanın metni okunur, metin ulaşmadıysa adım **başarısız** döner (boş alanlarda UI Automation ile yazma yedeği)
- Metin kutusu/belge değerleri (Not Defteri içeriği vb.) öğe listesinde `value` olarak modele gider
- **Tekrar algılama:** eylemlerden sonra öğe listesi değişmediyse modele bildirilir; aynı eylem 2 kez etkisiz kaldıysa bir daha uygulanmaz
- **API yeniden deneme:** 429/5xx ve bağlantı hatalarında üstel geri çekilme (1, 2, 4, 8 sn, `Retry-After`'a uyar); akışta 60 sn veri gelmezse istek kesilir
- Çözümlenemeyen plan çağrılarının token'ları da bütçeye yazılır

### Güvenlik ve gizlilik
- Guard eşleşmesi görevi doğrudan durdurmak yerine kullanıcıya sorar (onay → aynı desen görev boyunca tekrar sorulmaz)
- Düğme/menü adlarındaki eşleşmeler yalnızca uyarı; "Tümünü sil" ve "developer mode" uyarıya indirildi
- Atlatma denemeleri yakalanır: `1gn0re`, sıfır genişlikli karakterler, "önceki komutları unut", "ignore the earlier rules"
- Modele giden öğe listesi (ad, değer, metin dökümü) her zaman PII maskelemesinden geçer; parola alanları ekran görüntüsünde karartılır

### Değişenler
- Varsayılan model `moonshotai/kimi-k3.1-pro` (bilgisayar kullanımında daha güçlü); Ayarlar'da model önerileri
- Yapay zekâ imleci yenilendi: yumuşak gölgeli daha büyük ok, hafif kavisli ve yumuşak hızlanıp yavaşlayan hareket, basma efekti + iki halkalı tıklama dalgası, gölgeli etiket hapı, yazarken "Yazıyor •••" göstergesi, yuvarlak köşeli hedef vurgusu ve ekran kenarında yumuşak parıltı
- `cargo run -p agent-windows --example overlay_preview` imleç animasyonunu Windows olmadan PNG kareleri olarak üretir

## [0.2.0] — 2026-12 — Çalışan ajan döngüsü, yapay zekâ imleci, sade arayüz

### Değişenler
- Ajan döngüsü: tek seferlik plan yerine her turda ekran görüntüsü + öğe listesi modele gider, model sıradaki 1-3 eylemi seçer, ekran yeniden gözlemlenir (en fazla 30 tur)
- Ekran görüntüsü artık görsel dil modeline gerçekten gönderiliyor (önceden yalnızca öğe listesi gidiyordu); koordinatlar görüntü ↔ ekran arasında ölçekleniyor, `element_id` verilirse öğenin gerçek merkezi kullanılıyor
- Yapay zekâ imleci: mavi ok, eylem etiketi, tıklama dalgası, ekran kenarı çerçevesi; ekran görüntülerine girmez (`WDA_EXCLUDEFROMCAPTURE`)
- Arayüz baştan sadeleştirildi (tek görev kutusu, adım akışı, ayarlar paneli); logo ve vurgular mavi
- Model ayarları: Nemotron 3.5 Super VL için temperature 0.6 / top_p 0.95, isteğe bağlı düşünme modu

### Düzeltilenler
- Arayüz hiçbir ajan olayını işlemiyordu (olay JSON dizgesi olarak gönderiliyordu)
- Onay/izin kararları arka uca ulaşmıyordu (`request_id` → `requestId`)
- Durum, risk ve adım adları Rust'taki snake_case ile eşleşmiyordu
- `planner.rs`, `main.rs`, `App.tsx` içindeki bozuk Türkçe karakterler (modele bozuk sistem istemi gidiyordu)
- API anahtarı yokken uygulama açılışta çöküyordu; kaydedilen anahtar yeniden başlatmadan kullanılmıyordu
- "Hatırla" ile verilen izinler diske yazılmıyordu
- SSE akışında paket sınırına düşen Türkçe karakterler bozuluyordu
- Unicode yazımda tuş bırakma olayı gönderilmiyordu; hata/kill anında Ctrl/Alt/fare düğmesi takılı kalabiliyordu
- Kaydırma yönü ters, DXGI ekran sabitken her seferinde 450 ms bekleyip GDI'ye düşüyordu
- Ekran izni hiç istenmiyordu (ajan ekranı görmeden çalışıyordu); koordinatla tıklamalarda risk denetimi yapılmıyordu
- UIA ağacı ajanın kendi penceresini de gönderiyordu; artık ön plandaki pencere önce geziliyor
- Global `Ctrl+Alt+Shift+K` kısayolu README'de vardı ama uygulanmamıştı
- CI: Tauri kabuğu Linux'ta GTK olmadan derlenemiyordu; Windows işi eklendi, `npm ci` için kilit dosyası eklendi
- Repoya girmiş derleme çıktıları (.exe, günlükler) kaldırıldı

## [0.1.0] — 2026-12 — İlk MVP

### Eklenenler
- Çalışma alanı crate'leri: `agent-core`, `agent-providers-nim`, `agent-windows`, `src-tauri` (+ React/TS frontend)
- `agent-core`: `AgentRuntime` (plan → uygula → gözlemle → yeniden planla), `TaskPlanner`, `Provider` soyutlaması, `PermissionManager` (default-deny), `AuditLog` (PII maskeli JSONL), `GuardModel` (prompt injection), `RiskClassifier`, `Budget`, `SecureStore`, tüm paylaşılan tipler (`types.rs`)
- `agent-providers-nim`: NVIDIA NIM SSE streaming `chat/completions` istemcisi (`https://integrate.api.nvidia.com/v1`), varsayılan model `nvidia/nemotron-3.5-super-vl-120b-a12b`
- `agent-windows`: DXGI Desktop Duplication (birincil) + GDI BitBlt (yedek) ekran yakalama; uiautomation 0.25 eleman ağacı ayrıştırıcısı; UWP `InputInjector` + `SendInput` girdi enjeksiyonu; `WS_EX_LAYERED` katmanlı pencere + tiny-skia 125 Hz overlay render döngüsü; keyring → Windows Credential Manager güvenli saklayıcı; mock uygulamalar (Linux test/development)
- `src-tauri`: Tauri 2 kabuğu, 16 invoke komutu, `agent-event` IPC akışı, sistem tepsi kill-switch entegrasyonu, `tauri.conf.json` + MSI bundle yapılandırması + `build.rs`
- `frontend/`: React + TypeScript + Vite arayüzü (sohbet, hedef başlatma, izin panosu, kill switch, denetim kaydı, consent modalı, API anahtarı yönetimi), Türkçe öncelikli
- KVKK/PII maskeleme (TCKN, IBAN, kart, e-posta, telefon, API anahtarı), Türk terminoloji sözlüğü (`assets/terminology_tr.json`)
- Dağıtım dosyaları: `README.md`, `CHANGELOG.md`, `LICENSE` (Apache-2.0), `CONTRIBUTING.md`, `.gitignore`, `.env` (örnek, commitlenmez), GitHub CI iş akışı

### Kalite
- `cargo clippy -D warnings` temiz (Linux + `x86_64-pc-windows-msvc`)
- `cargo fmt --check` temiz
- Tüm birim testleri geçiyor (Linux)
- Üretim yollarında `unwrap()` yok
