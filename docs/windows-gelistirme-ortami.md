# Windows geliştirme ortamı (blueprint)

T_Agent'ı sıfırdan bir Windows makinesinde derlemek, test etmek ve çalıştırmak
için gerekenler. Adımlar Windows Server 2022 üzerinde kullanılan kurulumdan
derlenmiştir; Windows 10/11'de de aynıdır (farklar not edilmiştir).

## Gerekenler

| Bileşen | Sürüm | Neden |
|---|---|---|
| rustup + stable Rust (MSVC) | ≥ 1.83 (`Cargo.toml` → `rust-version`) | Çalışma alanı |
| Visual Studio 2022 Build Tools | VCTools iş yükü | MSVC bağlayıcı, `cl.exe` |
| Windows 11 SDK | 10.0.22621 (veya 26100) | `windows` crate'i, UIA, SendInput |
| Node.js LTS + npm | 22 (CI ile aynı) | React/Vite arayüzü |
| WebView2 Runtime | güncel | Tauri penceresi (Server 2022'de yüklü gelmez) |
| cargo-tauri (isteğe bağlı) | 2.x | `cargo tauri dev/build`, MSI |

## 1. Kurulum

### winget varsa (Windows 10/11)

```powershell
winget install --id Rustlang.Rustup -e
winget install --id OpenJS.NodeJS.LTS -e
winget install --id Microsoft.EdgeWebView2Runtime -e
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override `
  "--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 --add Microsoft.VisualStudio.Component.Windows11SDK.22621 --includeRecommended"
```

### Windows Server 2022 (winget yüklü gelmez)

Yükleyicileri doğrudan indirip aynı bileşenleri seçin (PowerShell, yönetici):

```powershell
$d = "$env:TEMP\tagent-setup"; New-Item -ItemType Directory -Force $d | Out-Null
Invoke-WebRequest https://aka.ms/vs/17/release/vs_BuildTools.exe -OutFile "$d\vs_BuildTools.exe"
& "$d\vs_BuildTools.exe" --quiet --wait --norestart `
  --add Microsoft.VisualStudio.Workload.VCTools `
  --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
  --add Microsoft.VisualStudio.Component.Windows11SDK.22621 `
  --includeRecommended | Out-Null

Invoke-WebRequest https://win.rustup.rs/x86_64 -OutFile "$d\rustup-init.exe"
& "$d\rustup-init.exe" -y --default-toolchain stable --default-host x86_64-pc-windows-msvc
```

Node.js LTS MSI'ını <https://nodejs.org> adresinden, WebView2 "Evergreen
Bootstrapper"ı <https://developer.microsoft.com/microsoft-edge/webview2/>
adresinden kurun.

Kurulumdan sonra terminali kapatıp açın (PATH) ve doğrulayın:

```powershell
rustc --version          # 1.83 veya üstü
cargo --version
node --version           # v22.x
npm.cmd --version
rustup component add clippy rustfmt
```

> Git Bash/MSYS kabuğunda `npm` betiği bazen çalışmaz; `npm.cmd` kullanın.

İsteğe bağlı: `cargo install tauri-cli --version "^2" --locked`

## 2. Derleme ve kontroller (CI ile aynı sıra)

```powershell
cd frontend
npm.cmd ci
npx.cmd tsc --noEmit
npm.cmd run build
cd ..
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Uygulamayı çalıştırmak: `cargo tauri dev` (veya `T_Agent_Launch.bat`).
MSI paketlemesi: `MSI_INSTRUCTIONS_WINDOWS.txt`.

## 3. API anahtarları

Anahtarlar kaynak koda veya depoya yazılmaz; ortam değişkeninden okunur:

```powershell
setx EVREN_API_KEY "<anahtar>"
# yalnızca tr-winbench ölçümleri için:
setx NIM_API_KEY "<anahtar>"
setx NIM_BASE_URL "<adres>"
```

## 4. Bilinen notlar

- `cargo fmt --all --check`, `main` dalında `agent-goclick/` ve
  `src-tauri/src/local_model.rs` dosyalarındaki eski biçim farkları yüzünden
  kırmızıdır. Bunlar ayrı bir commit'te `cargo fmt --all` ile düzeltilmelidir.
- VM'de (Hyper-V, RDP) fare/klavye olayları Windows tarafından "injected"
  işaretlenir; fiziksel devralma VM'de test edilemez. Bkz.
  [gercek-donanim-testi.md](gercek-donanim-testi.md).
- Linux'tan Windows kodunu derleyip denetlemek mümkündür (testleri çalıştırmaz):
  `rustup target add x86_64-pc-windows-msvc` ve
  `cargo clippy -p agent-windows --target x86_64-pc-windows-msvc --all-targets -- -D warnings`.
