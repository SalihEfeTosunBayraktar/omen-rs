<div align="center">

<img src="assets/logo.png" alt="omen-rs logo" width="96" height="96" />

<h1>omen-rs</h1>

<p>
  <strong>HP Victus / OMEN dizüstüler için yerel Rust fan kontrolcüsü ve donanım izleyici tepsi paneli.</strong><br />
  ~400 MB'lık OMEN Gaming Hub yığını yerine 120 sn EC fan düşme hatasını gideren tek ~1.9 MB <code>.exe</code>.
</p>

<p>
  <a href="https://github.com/SalihEfeTosunBayraktar/omen-rs/releases/latest"><img src="https://img.shields.io/badge/release-v0.1.0-E9536A?style=flat-square" alt="Release v0.1.0" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-0067C0?style=flat-square" alt="Windows 10 / 11" />
  <img src="https://img.shields.io/badge/size-~1.9%20MB-2ea043?style=flat-square" alt="Size ~1.9 MB" />
  <img src="https://img.shields.io/badge/built%20with-Rust-dea584?style=flat-square" alt="Built with Rust" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-8b949e?style=flat-square" alt="MIT License" /></a>
</p>

<p>
  <a href="README.md">English</a> &middot; <strong>Türkçe</strong>
</p>

<p>
  <a href="https://github.com/SalihEfeTosunBayraktar/omen-rs/releases/latest">
    <img src="https://img.shields.io/badge/Download-omen--rs.exe%20(v0.1.0)-E9536A?style=for-the-badge" alt="Download omen-rs.exe (v0.1.0)" />
  </a>
</p>

</div>

---

## Ekran Görüntüleri

<table align="center">
  <tr>
    <td align="center" valign="top">
      <img src="docs/screenshots/main-dark.png" alt="Main flyout (Dark)" width="320" /><br />
      <sub><strong>Ana Panel</strong> &mdash; Canlı telemetri, fan modları, termal profil</sub>
    </td>
    <td align="center" valign="top">
      <img src="docs/screenshots/main-light.png" alt="Light theme" width="320" /><br />
      <sub><strong>Açık Tema</strong> &mdash; 4 koyu + 1 açık tema, TR/EN</sub>
    </td>
  </tr>
  <tr>
    <td align="center" valign="top">
      <img src="docs/screenshots/curve-dark.png" alt="Custom fan curve" width="320" /><br />
      <sub><strong>Özel Fan Eğrisi</strong> &mdash; Sürüklenebilir noktalar, hazır ayarlar, profiller</sub>
    </td>
    <td align="center" valign="top">
      <img src="docs/screenshots/settings-dark.png" alt="Settings" width="320" /><br />
      <sub><strong>Ayarlar</strong> &mdash; Otomatik başlatma, güvenlik, OGH uyumluluğu</sub>
    </td>
  </tr>
</table>

---

## Neden `omen-rs`?

HP OMEN Gaming Hub (OGH), yalnızca fan eğrisi ve termal profil yönetmek için arka planda **300–438 MB RAM** tutar. `omen-rs` tek bir yerel Rust programıdır (Win32 + Direct2D/DirectWrite): tepside gizliyken **~24 MB özel bellek ve ~%0 CPU** ile bekler, HP'nin `root\WMI:hpqBIntM` BIOS arayüzüyle doğrudan konuşur ve HP Victus `8C9C` kartındaki **120 saniyelik EC watchdog fan düşmesini** 45 saniyelik canlı tutma sinyali, güvenli 3 adımlı `MaxFan -> Auto` devri ve otomatik `ThermalGuard` korumasıyla giderir.

## Öne Çıkanlar

- **Yerel Windows 11 tepsi paneli**: Sağ altta açılan, odak kaybında ve `Esc` ile gizlenen 372 px panel; `--minimized` ile oturum açılışında hiç görünmez, Explorer yeniden başlarsa tepsi simgesi geri eklenir.
- **Fan modları**: Otomatik (termal profil), Manuel (bağlanabilir CPU/GPU kaydırıcıları), Özel Eğri (sürüklenebilir noktalar, sensör seçimi, histerezis, kayıtlı profiller), Maks.
- **Güvenlik**: 45 sn EC canlı tutma, aşırı ısınma ve fan durması için `ThermalGuard`, kapanışta BIOS Auto devri, `SYSTEM` önyükleme görevi.
- **Tema ve dil**: 5 WCAG AA tema (nötr taban + tek vurgu rengi), tam TR/EN; tüm metin ve ayarlar `config/` altında.

Derleme, CLI ve mimari ayrıntıları için [README.md](README.md) dosyasına bakın.

## Lisans

**MIT** — ayrıntılar için [LICENSE](LICENSE).
