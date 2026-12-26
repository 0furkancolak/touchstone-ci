<div align="center">

<img src="assets/logo/logo.svg" width="112" alt="Touchstone CI logosu">

<h1>Touchstone CI</h1>

Gelen her commit'i kendi bilgisayarınızda, ağı kapalı ve sınırları dar bir Docker konteynerinde test eder.

[Web sitesi](https://touchstone-ci.nafru.com/) | [İndirme](https://github.com/0furkancolak/touchstone-ci/releases/latest) | [Sponsor](https://github.com/sponsors/nafrucom)

[English](README.md) | Türkçe | [Deutsch](README.de.md)

[![Son sürüm](https://img.shields.io/github/v/release/0furkancolak/touchstone-ci?label=s%C3%BCr%C3%BCm)](https://github.com/0furkancolak/touchstone-ci/releases/latest)
[![CI durumu](https://github.com/0furkancolak/touchstone-ci/actions/workflows/ci.yml/badge.svg)](https://github.com/0furkancolak/touchstone-ci/actions/workflows/ci.yml)
[![Lisans: Apache-2.0](https://img.shields.io/badge/lisans-Apache--2.0-blue)](LICENSE)

</div>

![Terminal: touchstone-ci list biri kalan, ikisi geçen üç commit gösteriyor, log kalan adımı ve mesajını, stats her adımın geçme oranını yazıyor](docs/ekran.png)

## Bende çalışıyordu

Testleri kendi klasörünüzde çalıştırınca sonuca her şey karışır: eklemeyi unuttuğunuz bir dosya, makinenizde kurulu bir paket, açık kalmış bir servis. Commit'in tek başına çalışıp çalışmadığını çoğu zaman uzaktaki CI söyler, o da push'tan sonra.

Touchstone CI bu denetimi bilgisayarınıza getirir. Yalnızca commit'in içindekini alır, bir konteynerde açar ve adımlarınızı orada çalıştırır. Çalışma dizininiz, index'iniz ve dallarınız olduğu gibi kalır. Siz çalışmaya devam ederken her commit için bir sonuç ve bir log oluşur.

## Özellikler

- **Dallarınızı izler.** Program kapalıyken gelen commit'ler bir sonraki açılışta test edilir.
- **Sınırlar baştan dardır.** Ağ ve ek yetki yoktur. 1024 MB bellek, bir işlemci, 256 süreç ve adım başına 600 saniye verilir. Ağ ve sınırlar değiştirilebilir.
- **Birden çok sürüm, tek dosya.** Aynı adımlar `python:3.12` ve `python:3.13` içinde çalışabilir.
- **Koşullar ve saklanan dosyalar.** Adımlar her zaman, yalnızca hatadan sonra ya da belirli dosyalar değişince çalışabilir. Rapor gibi dosyalar saklanabilir.
- **Commit kendi sınırını gevşetemez.** Adım dosyası başlangıçta çalışma dizininizden okunur. Makinenize dokunan ayarlar, hiçbir commit'in değiştiremediği ayrı bir dosyadadır.
- **Kararsız adımları gösterir.** `stats` süreleri ve aynı commit'te hem geçen hem kalan adımları listeler.
- **Arkasını toplar.** Konteynerler başarıda, hatada, zaman aşımında ve Ctrl-C'de silinir. Yalnızca kendi konteynerlerine dokunur.
- **Betiklerde kullanılabilir.** Anlamı belli çıkış kodları, `list --json`, HTML rapor ve bildirim komutu vardır.

## Kurulum

git 2.31 veya üstü, `docker` komutu ve çalışan bir Docker gerekir. Windows'ta Docker'ın Linux konteynerleri çalıştırıyor olması gerekir.

### macOS ve Linux

[Homebrew](https://brew.sh) ile. Mac paketi Apple Silicon ve Intel işlemcide çalışır.

```sh
brew install 0furkancolak/tap/touchstone-ci
```

### Windows

[Scoop](https://scoop.sh) ile:

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install touchstone-ci
```

### Kurulum dosyaları

[Son sürümün sayfasında](https://github.com/0furkancolak/touchstone-ci/releases/latest) Windows için `-setup.exe`, Debian ve Ubuntu için `.deb`, diğer Linux sistemleri için `.tar.gz` bulunur. Mac paketi imzalı ve Apple onaylıdır. Windows dosyası imzasızdır, bu yüzden Windows açılışta uyarır.

### Kaynaktan derleme

Rust 1.89 veya üstü gerekir:

```sh
git clone https://github.com/0furkancolak/touchstone-ci
cd touchstone-ci
cargo install --locked --path .
```

## Hızlı başlangıç

`touchstone-ci init` projenize uygun ilk `touchstone-ci.toml` dosyasını yazar. Dosya şöyle görünebilir:

```toml
image = "alpine:3.20"

[[steps]]
name = "lint"
run = "sh -n test.sh"

[[steps]]
name = "test"
run = "sh ./test.sh"
```

Ardından aynı dizinde:

```sh
touchstone-ci check          # dosyayı hiçbir şey çalıştırmadan denetler
touchstone-ci run --follow   # HEAD'i hemen test eder ve çıktıyı gösterir
touchstone-ci watch --tui    # commit bekler, canlı ekran açar
touchstone-ci list           # geçmiş sonuçlar
touchstone-ci log HEAD~1     # tek bir commit'in logu
touchstone-ci rerun          # geçmeyen commit'leri yeniden test eder
```

`run` komutunun çıkış kodları: 0 (geçti), 1 (kaldı veya süre doldu), 2 (test edilemedi), 130 (durduruldu).

## Sınırlar

- **Docker'ın yalıtımı bir sanal makine kadar güçlü değildir.** Kötü niyetli kod için tek başına yeterli sayılmamalıdır.
- `.git/touchstone-ci/local.toml` içindeki bildirim komutu konteynerin dışında, kendi bilgisayarınızda çalışır.
- **Windows'ta gerçek Docker ile hiç denenmedi**, orada elle kullanan da olmadı. Testler orada `docker` yerine geçen bir programla çalışır.
- **macOS'ta yalnızca OrbStack ile denendi.** Docker Desktop, Colima ve gerçek bir Intel Mac denenmedi. Linux'ta Docker 29 ile çalıştırıldı.
- Bağımlılık indiren testler için bunları içeren bir imaj, salt okunur bir önbellek ya da `network = "bridge"` gerekir.
- `disk_mb` yazılmazsa disk kullanımı sınırlanmaz. Kullanım saniyede bir ölçülür, hızlı yazan bir adım sınırı kısa süre aşabilir.
- Bir depoda aynı anda tek bir `watch`, `run` veya `rerun` çalışabilir. `--jobs` bunun içinde birden çok konteyner çalıştırır.
- GitHub Actions dosyalarını çalıştırmaz. Adımlar sıradan kabuk komutlarıdır.

[Sınırların tamamı](docs/usage.tr.md#sınırlar)

## Belgeler

- [Ayrıntılı kullanım](docs/usage.tr.md): bütün komutlar ve seçenekler, bütün ayarlar, çıkış kodları, çalışma biçimi ve bütün sınırlar
- [Değişiklikler](CHANGELOG.md) (İngilizce)

## Katkı

Hatalar ve öneriler için [issue sayfasını](https://github.com/0furkancolak/touchstone-ci/issues) kullanabilirsiniz. Testleri `cargo test` çalıştırır. Güvenlik sorunları herkese açık issue olarak yazılmamalıdır. Özel bildirimin yolu [SECURITY.md](SECURITY.md) dosyasındadır.

## Destek

Touchstone CI işinize yarıyorsa [GitHub Sponsors](https://github.com/sponsors/nafrucom) üzerinden destek olabilirsiniz. Destek olsanız da olmasanız da bütün özellikler ücretsiz kalır. Diğer konular için [Nafru iletişim sayfasını](https://nafru.com/tr/iletisim) kullanabilirsiniz.

## Lisans

[Apache-2.0](LICENSE). Programın içindeki yazılımların lisansları [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) dosyasındadır.
