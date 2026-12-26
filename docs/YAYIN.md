# Yayınlama

Bu adımlar yalnızca repo sahibi içindir. Hiçbiri kendiliğinden çalışmaz.

## İlk yayından önce

1. Repoyu Settings → General → Danger Zone altında herkese açabilirsiniz. Commit geçmişi de herkese açılır; commit mesajlarındaki `claude.ai/code/session_...` bağlantıları görünür.
2. Settings → Advanced Security altında "Private vulnerability reporting" seçeneğini açabilirsiniz. `SECURITY.md` bunu kullanır.
3. Settings → General → Social preview alanına `assets/logo/social.png` dosyasını yükleyebilirsiniz.

## Apple imzası

İmza olmadan da paket oluşur, ancak macOS indirilen programı ilk açılışta engeller. Uyarısız açılması için ücretli Apple Developer üyeliği gerekir.

1. developer.apple.com adresinde "Developer ID Application" sertifikası oluşturup Keychain Access'ten parolalı `.p12` olarak dışa aktarabilirsiniz.
2. App Store Connect → Users and Access → Integrations altında bir API anahtarı oluşturup `.p8` dosyasını indirebilirsiniz.
3. Settings → Secrets and variables → Actions altına şu değerleri ekleyebilirsiniz:

| Ad | Değer |
| --- | --- |
| `MACOS_CERTIFICATE` | `base64 -i sertifika.p12` çıktısı |
| `MACOS_CERTIFICATE_PASSWORD` | `.p12` parolası |
| `NOTARY_KEY` | `base64 -i AuthKey.p8` çıktısı |
| `NOTARY_KEY_ID` | Anahtarın kimliği |
| `NOTARY_ISSUER` | Aynı sayfadaki Issuer ID |

Bu dosyalar ve değerler repoya konmaz. İmzalama ve Apple onayı 25.12.2026'da bir Mac'te (macOS 27.3, Apple M4) `packaging/package.sh` ve `notarytool` ile denendi: onaylanan paket, karantina işareti varken uyarısız çalıştı. GitHub Actions üzerindeki imzalama henüz denenmedi.

## Yeni sürüm

1. `Cargo.toml` içindeki sürümü ve `CHANGELOG.md` dosyasını güncelleyebilirsiniz.
2. Bağımlılık değiştiyse lisans listesi tek komutla yenilenir (Python 3.11 veya üstü gerekir). Telif sahibi bulunamayan bir kitaplık varsa betik durur ve adını yazar; bilgiyi `packaging/licenses.toml` dosyasına ekleyebilirsiniz:

   ```sh
   cargo install cargo-about --locked --features cli
   python3 packaging/licenses.py
   ```
3. Actions → Release → Run workflow ile paketleri etiketsiz deneyebilirsiniz.
4. `v0.1.0` gibi, sürümle aynı adı taşıyan bir etiket gönderdiğinizde `Release` işi testleri macOS, Linux ve Windows'ta çalıştırır, paketleri ve `SHA256SUMS` dosyasını bir taslak sürüme ekler. Taslağı yalnızca siz görürsünüz ve elle yayınlarsınız.

Özel repoda macOS dakikaları Linux'un on katı sayılır. Herkese açık repoda Actions ücretsizdir.
