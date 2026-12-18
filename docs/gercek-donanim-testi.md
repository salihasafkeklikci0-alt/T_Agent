# Fiziksel devralma: gerçek donanım test senaryoları

**Durum: doğrulanmadı.** Aşağıdaki senaryolar gerçek fare ve klavyesi olan,
fiziksel bir Windows bilgisayarda (VM, RDP veya uzak masaüstü değil) elle
yürütülmelidir. VM'de Windows tüm girdileri "injected" işaretlediği için
devralma orada tetiklenmez; VM sonuçları bu tabloyu doldurmak için kullanılmaz.

## Hazırlık

1. Sürüm: bu dalın derlemesi (`cargo tauri dev` veya MSI).
2. Günlük: `RUST_LOG=agent_windows=debug,agent_core=debug` ile başlatın.
   Devralmada günlükte `takeover-mouse`, `takeover-key` veya `double-escape`
   kaynağıyla "Kill switch" satırı görülür.
3. Uzun süren bir görev seçin; ör. "Not Defteri'ni aç ve 'Merhaba dünya,
   bugün hava çok güzel' yaz". Ajanın imleci hareket ederken müdahale edin.

## Senaryolar

| # | Adım | Beklenen | Sonuç |
|---|---|---|---|
| 1 | Ajan imleci taşırken fareyi belirgin şekilde oynatın | Ajan durur, "Fareyi kullandığınız için ajan durdu" mesajı | ☐ |
| 2 | Fareyi çok yavaş, toplam ~10 px kaydırın | Küçük adımlar birikir, durur (6 px eşiği) | ☐ |
| 3 | Fareye hafifçe dokunun (< 6 px titreme) | Ajan **durmaz** | ☐ |
| 4 | Ajan çalışırken sol tıklayın (fareyi oynatmadan) | Durur | ☐ |
| 5 | Sağ ve orta tıklama ile tekrarlayın | Durur | ☐ |
| 6 | Tekerleği bir çentik çevirin (dikey ve yatay) | Durur | ☐ |
| 7 | Ajan yazarken herhangi bir harf tuşuna basın | Durur, "Klavyeyi kullandığınız için…" | ☐ |
| 8 | 600 ms içinde iki kez Esc | Durur ("Çift Esc") | ☐ |
| 9 | Onay penceresi açıkken fareyi oynatın | Ajan **durmaz**, fare serbest | ☐ |
| 10 | Onay penceresi açıkken çift Esc | Durur, onay reddedilir | ☐ |
| 11 | Durduktan sonra "Devam et" | Ajan yeniden çalışır; yeni girdi olmadan kendini durdurmaz | ☐ |
| 12 | Hiç dokunmadan bütün görevi izleyin | Ajan kendi hareketleriyle **kendini durdurmaz** | ☐ |
| 13 | Çok monitörde ve %125/%150 ölçekte 1 ve 12'yi tekrarlayın | Aynı sonuç | ☐ |

## Basılı kalan girdi (durdurma sırasında)

Ajan bir tuş kombinasyonunun (ör. Ctrl+S) veya tıklamanın ortasındayken
durdurulursa, ajanın bastığı tuş/düğme serbest bırakılmalıdır.

| # | Adım | Beklenen | Sonuç |
|---|---|---|---|
| 14 | "Ctrl+A ile tümünü seç" isteyin, kombinasyon sırasında Ctrl+Alt+Shift+K | Durduktan sonra Not Defteri'nde harf yazınca seçim/kısayol tetiklenmez (Ctrl takılı değil) | ☐ |
| 15 | Tıklama sırasında fareyi oynatın | Sürükleme/seçim oluşmaz (sol düğme takılı değil) | ☐ |
| 16 | Kendi elinizle Shift basılı tutarken ajanı durdurun | Shift'iniz **bırakılmaz** (yalnızca ajanınki bırakılır) | ☐ |

Not: Enjekte edilen tuşun basılı süresi 15–30 ms olduğundan 14 ve 15'i elle
yakalamak zordur; birkaç kez tekrarlayın. Bu yol için otomatik test yalnızca
kayıt mantığını (`HeldInputs`) kapsar; Windows'taki gerçek bırakma elle
doğrulanmalıdır.

## Kayıt

Her satır için ✔/✘, Windows sürümü, fare/klavye modeli (USB/Bluetooth/dokunmatik
yüzey) ve günlükten ilgili satırı ekleyin. Dokunmatik yüzey (touchpad) ve kalem
girdisi ayrı satır olarak not edilmelidir; davranışları fareden farklı olabilir.
