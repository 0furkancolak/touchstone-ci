<p align="center"><img src="assets/logo/logo.svg" width="128" alt="touchstone-ci logosu"></p>

# touchstone-ci

[English](README.en.md)

Yerel git dallarını izler, gelen her commit'i ağsız ve sınırlı bir Docker konteynerinde test eder, commit başına log ve sonuç saklar.

Çalışma dizininize, index'inize ve dallarınıza dokunmaz. Testler, commit'in ayrı bir dizine çıkarılmış kopyasında çalışır.

## Kurulum

**macOS ve Linux**, [Homebrew](https://brew.sh) ile. Mac paketi Apple Silicon ve Intel işlemcide çalışır:

```sh
brew install 0furkancolak/tap/touchstone-ci
```

**Windows**, [Scoop](https://scoop.sh) ile:

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install touchstone-ci
```

Kurulum dosyaları [son sürümün sayfasında](https://github.com/0furkancolak/touchstone-ci/releases/latest): Windows için `-setup.exe`, Debian ve Ubuntu için `.deb`. Windows dosyası imzasız olduğu için ilk açılışta uyarı çıkar.

Gerekenler: git 2.31 veya üstü, `docker` komutu ve çalışan bir Docker.

touchstone-ci, Docker'a yalnızca `docker` komutuyla ulaşır. Bu yüzden soketi aramaz, `docker` hangi adresi kullanıyorsa (`DOCKER_HOST` veya seçili `docker context`) onu kullanır. macOS'ta OrbStack ek ayar istemez. Windows'ta Docker'ın Linux konteynerleri çalıştırıyor olması gerekir, Windows konteynerleri desteklenmez.

**Paketten:** [Releases](https://github.com/0furkancolak/touchstone-ci/releases) sayfasından sisteminize uygun arşivi ve `SHA256SUMS` dosyasını indirebilirsiniz. macOS (Apple Silicon ve Intel), Linux (x86-64) ve Windows (x86-64) için paket vardır. Arşivi açtıktan sonra programı `PATH` içindeki bir dizine kopyalayabilirsiniz:

```sh
tar -xzf touchstone-ci-0.2.0-x86_64-unknown-linux-gnu.tar.gz
sudo install touchstone-ci-0.2.0-x86_64-unknown-linux-gnu/touchstone-ci /usr/local/bin/
```

macOS paketi `.zip` biçimindedir, imzalı ve Apple onaylıdır. Windows paketi imzasızdır, elle indirilirse Windows ilk açılışta uyarır.

**Kaynaktan,** Rust 1.89 veya üstü ile:

```sh
git clone https://github.com/0furkancolak/touchstone-ci
cd touchstone-ci
cargo install --locked --path .
```

## Çalıştırma

Test edilecek depoya bir `touchstone-ci.toml` koyabilirsiniz. `touchstone-ci init` projenize uygun bir başlangıç dosyası yazar, `touchstone-ci check` dosyayı hiçbir şey çalıştırmadan denetler.

```toml
image = "alpine:3.20"

[[steps]]
name = "lint"
run = "sh -n test.sh"

[[steps]]
name = "test"
run = "sh ./test.sh"
```

Ardından o dizinde izlemeyi başlatabilirsiniz:

```console
$ touchstone-ci watch
watching branch main, Ctrl-C stops
db45b5e530 failing
  lint: running
  lint: passed in 0.0s
  test: running
  test: failed in 0.0s (exit code 3)
result: failed in 0.5s

$ touchstone-ci list
COMMIT      RESULT           TIME       AGE  SUBJECT
db45b5e530  failed           0.5s       28s  failing [step: test]
705e176188  passed           0.9s       32s  good

$ touchstone-ci log db45b5e530
[touchstone-ci] step: lint
[touchstone-ci] lint: passed in 0.0s
[touchstone-ci] step: test
bad
[touchstone-ci] test: failed in 0.0s (exit code 3)
[touchstone-ci] result: failed in 0.5s
```

| Komut | Ne yapar |
| --- | --- |
| `touchstone-ci watch [--branch DAL]...` | Yeni commit'leri bekler ve test eder. `--branch` birden çok kez verilebilir, verilmezse o an seçili olan dal izlenir. |
| `touchstone-ci run [COMMIT] [--follow]` | Tek bir commit'i hemen test eder, varsayılan `HEAD`. `--follow` adımların çıktısını canlı gösterir. |
| `touchstone-ci rerun [--limit SAYI]` | Sonucu `failed`, `timed-out`, `error` veya `interrupted` olan en yeni commit'leri yeniden test eder, varsayılan en çok 10. |
| `touchstone-ci init` | Projeye bakıp (Rust, Go, Node, Python veya genel) örnek `touchstone-ci.toml` yazar. Var olan dosyayı değiştirmez. |
| `touchstone-ci check` | Adım dosyasını ve yerel ayarları denetler, geçerli değerleri özetler. |
| `touchstone-ci list [--limit SAYI] [--json]` | Geçmiş sonuçları yeniden eskiye listeler. |
| `touchstone-ci status [COMMIT]` | Bir commit'in sonucunu yazar ve çıkış koduyla bildirir. |
| `touchstone-ci log [COMMIT] [--color]` | Bir commit'in logunu yazar. `--color` testlerin kendi renklerini korur ve sonuç satırlarını renklendirir. Kısa kimlik, dal adı veya `HEAD~1` verilebilir. |
| `touchstone-ci stats` | Adım başına çalışma sayısı, geçme oranı, ortanca süre, süre eğilimi ve kararsız (aynı commit'te hem geçen hem kalan) adımları gösterir. |
| `touchstone-ci report --output DOSYA [--limit SAYI]` | Son sonuçları, logların son 64 KB'ını ve istatistikleri tek bir HTML dosyasına yazar. Yalnızca eski bir raporun üzerine yazar. |
| `touchstone-ci prune --keep SAYI [--dry-run]` | En yeni SAYI sonuç dışındakileri loglarıyla siler. `--dry-run` yalnızca silinecekleri gösterir. |
| `touchstone-ci clean` | Zorla kapatılmış bir touchstone-ci'dan kalan konteynerleri siler. |

Bütün komutlar `--repo YOL` seçeneğini, `watch`, `run`, `rerun` ve `check` ayrıca `--config DOSYA` seçeneğini kabul eder. `watch`, `run` ve `rerun`, aynı anda çalışacak konteyner sayısını `--jobs SAYI` ile alabilir, varsayılan 1.

`run` ve `rerun` komutlarının çıkış kodları: `0` geçti, `1` test başarısız veya süre doldu, `2` testler çalıştırılamadı, `130` durduruldu. `watch` durdurulduğunda `0` ile çıkar, testlerin sonucu çıkış kodunu etkilemez. Başlatılamazsa kod `2` olur.

`status` komutunun çıkış kodları: `0` geçti, `1` test başarısız veya süre doldu, `2` testler çalıştırılamadı, `3` henüz sonuç yok (test edilmedi, sürüyor veya yarıda kesildi).

`watch` için ek seçenekler:

- `--tui`: Satırlar yerine canlı bir ekran gösterir: dallar ve bekleyen commit sayısı, çalışan adımlar, sonuçlar, uyarılar. `q` veya Ctrl-C ile durur.
- `--latest-only`: Birden çok commit birlikte gelirse yalnızca en yenisi test edilir.
- `--retries SAYI` ve `--retry-wait SANİYE`: Docker sorunu yüzünden `error` alan commit yeniden denenir. Varsayılan 3 deneme ve ilk beklemede 10 saniyedir, bekleme her denemede ikiye katlanır (en çok 5 dakika). Başarısız testler yeniden denenmez.
- `--interval SANİYE`: Dallara bakma aralığı, varsayılan 2.

Durdurmak için Ctrl-C yeterlidir. Ctrl-\, `kill` (SIGTERM) ve terminalin kapanması (SIGHUP) da aynı temizliği yapar ve aynı çıkış kodlarını verir. Windows'ta Ctrl+Break de böyledir.

### Ayarlar

Aşağıdaki değerler varsayılandır, yazmasanız da geçerlidir:

```toml
network = "none"      # ağ gerekiyorsa "bridge"

[limits]
memory_mb = 1024      # swap kapalıdır
cpus = 1.0
processes = 256
step_seconds = 600    # her adım için ayrı ayrı
log_mb = 10           # fazlası loga yazılmaz, adım çalışmayı sürdürür
artifacts_mb = 50     # bir imajın saklanan bütün dosyaları için
```

`limits` altında varsayılanı olmayan bir ayar daha vardır: `disk_mb`, konteynerin yazabileceği alanı sınırlar. Aşılırsa adım başarısız sayılır.

Adımlar birden çok imajda çalıştırılabilir ve koşula bağlanabilir:

```toml
images = ["python:3.12", "python:3.13"]   # `image` yerine, en çok 16

[[steps]]
name = "test"
run = "python -m unittest"
artifacts = ["build/report"]    # adımdan sonra saklanacak dosya veya dizinler

[[steps]]
name = "docs"
run = "sh docs/check.sh"
changed = ["docs", "README.md"] # yalnızca commit bunlardan birini değiştirdiyse

[[steps]]
name = "cleanup"
run = "sh cleanup.sh"
when = "always"                 # veya "failure", varsayılan "success"
```

- Her imaj kendi konteynerinde çalışır ve ayrı bir log alır. Sonunda imaj başına bir sonuç satırı yazılır. Commit, ancak bütün imajlarda geçerse geçmiş sayılır.
- `always` adımı önceki bir adım başarısız olsa da, `failure` adımı yalnızca o durumda çalışır. İkisi de commit'in sonucunu düzeltmez. Ctrl-C'den ve Docker hatasından sonra çalışmazlar.
- `changed` koşulu tutmayan adım `skipped` olarak görünür ve sonucu bozmaz.
- Saklanan dosyalar `.git/touchstone-ci/runs/<commit>/artifacts/` altına kopyalanır, sonraki imajlar için `artifacts-2`, `artifacts-3` gibi. Bulunamayan veya sınırı aşan dosya uyarı olarak yazılır, testi başarısız yapmaz.

Bilinmeyen alanlar ve aralık dışındaki değerler hata verir.

### Yerel ayarlar

Ana makineye dokunan ayarlar ayrı bir dosyada, `.git/touchstone-ci/local.toml` içinde durur ve isteğe bağlıdır:

```toml
jobs = 2      # aynı anda en çok kaç konteyner çalışsın, varsayılan 1
keep = 200    # her sonuçtan sonra yalnızca en yeni 200 sonuç kalsın, varsayılan: hepsi

[notify]
run = 'echo "$TOUCHSTONE_CI_COMMIT $TOUCHSTONE_CI_RESULT $TOUCHSTONE_CI_SECONDS" >> results.txt'
timeout_seconds = 10

[[cache]]
source = "/home/kullanici/paketler"    # macOS'ta "/Users/kullanici/paketler" gibi
target = "/cache/paketler"
```

- `jobs`, `--jobs` verilmediğinde geçerlidir. Bellek ve işlemci sınırları konteyner başınadır, yani toplam kullanım bu sayıyla çarpılır.
- `keep`, süren bir çalışmanın sonucuna dokunmaz.
- `notify`, her sonuçtan sonra **kendi bilgisayarınızda** `sh -c` ile, Windows'ta `cmd /c` ile çalışır. Commit kimliğini, sonucu (`passed`, `failed`, `timed-out`, `error`, `list --json` ile aynı yazım) ve süreyi ortam değişkeni olarak alır. `.git/touchstone-ci` dizininde başlar. Süresi dolarsa durdurulur, hatası yalnızca uyarı olarak yazılır ve CI sonucunu değiştirmez. Ctrl-C ile durdurulan çalışmalar için çalışmaz.
- `cache`, bir dizini konteynere salt okunur bağlar. Ağ kapalıyken önceden indirilmiş bağımlılıkları kullanmak içindir. `/`, ev dizininin tamamı, `~/.ssh`, macOS anahtar zinciri ve Docker'ın soketini içeren dizinler gibi kaynaklar reddedilir.

Windows'ta aynı dosya şöyle görünür. Ters eğik çizgiler için yolu tek tırnakla yazabilirsiniz:

```toml
[notify]
run = '(echo %TOUCHSTONE_CI_COMMIT% %TOUCHSTONE_CI_RESULT% %TOUCHSTONE_CI_SECONDS%)>> results.txt'

[[cache]]
source = 'C:\paketler'
target = "/cache/paketler"
```

- `notify` komutu tek satır olmalıdır, `cmd` sonraki satırları çalıştırmaz.
- `cache` kaynağı harfi olan bir sürücüde bulunmalıdır, ağ yolları (`\\sunucu\paylaşım`) reddedilir. Reddedilen dizinlere `AppData` içindeki Docker, Microsoft ve GnuPG dizinleri, `C:\ProgramData\Docker` ve `C:\Windows\System32\config` de girer.

Bu ayarlar `touchstone-ci.toml` içine yazılamaz. O dosya deponun parçasıdır ve bir `git pull` onu değiştirebilir, `.git` altındaki dosyayı ise hiçbir commit değiştiremez. Commit başlığı da bildirim komutuna bilerek verilmez, çünkü onu commit'i yazan kişi belirler.

## Nasıl çalışır

1. `watch`, dalların ucuna 2 saniyede bir bakar. İlk çalıştırmada yalnızca konumu kaydeder, eski commit'leri test etmez. Sonraki çalıştırmalarda kaldığı yerden devam eder, yani kapalıyken gelen commit'ler de test edilir.
2. Commit, geçici bir index ile `.git/touchstone-ci/work` altında yeni bir dizine çıkarılır.
3. İmaj yerelde yoksa `docker pull` ile indirilir. Konteyner ağsız, yetkisiz (`--cap-drop ALL`, `no-new-privileges`) ve bellek, işlemci, süreç sayısı sınırlarıyla oluşturulur. Dosyalar `/workspace` içine, sahibi root olarak kopyalanır, bilgisayarınızdan hiçbir dizin bağlanmaz. Tek istisna, yerel ayarlarda sizin yazdığınız salt okunur önbelleklerdir.
4. Adımlar aynı konteynerde sırayla `sh -c` ile çalışır. İlk başarısız adımdan sonra yalnızca `when` ile istenen adımlar çalışır.
5. `jobs` 1'den büyükse dallar, commit'ler ve imajlar bu sınır içinde aynı anda test edilir. Aynı commit iki dalda birden gelse de bir kez test edilir.
6. Konteyner ve geçici dizin her durumda silinir: başarı, hata, zaman aşımı, Ctrl-C ve diğer durdurma sinyalleri.

Konteynerler, deponun yolunu taşıyan `touchstone-ci.owner` etiketiyle işaretlenir ve yalnızca bu etiketi taşıyanlar silinir. Paralel çalışmada her iş, ikinci bir etiketle yalnızca kendi konteynerini siler. touchstone-ci zorla kapatılırsa (`kill -9`) kalan konteyneri bir sonraki `watch`, `run` veya `clean` temizler. Windows'ta çalışan `docker` komutları da touchstone-ci ile birlikte kapanır. Bunların hiçbiri çalıştırılmazsa, başlamış konteyner adım sürelerinin toplamı artı 5 dakika sonunda kendiliğinden kapanır ve silinir.

Sonuçlar `.git/touchstone-ci/runs/<commit>/` altında `result.toml` ve `log.txt` (sonraki imajlar için `log-2.txt` gibi) olarak durur. Aynı commit yeniden test edilirse eski sonucun yerini yenisi alır. `stats` için adım süreleri ayrıca `history.jsonl` dosyasına eklenir, bu dosya en çok 4 MB olur.

`touchstone-ci.toml` test edilen commit'ten değil, çalışma dizininden ve yalnızca başlangıçta okunur. Böylece bir commit kendi sınırlarını gevşetemez. Dosyayı değiştirdikten sonra `watch` komutunu yeniden başlatmanız gerekir.

### Kod düzeni

| Modül | Konu |
| --- | --- |
| `commands` | Komutların uygulanması |
| `watch` | Yeni commit'leri bulur, sıraya koyar |
| `parallel` | Aynı anda çalışan iş sayısı |
| `tester` | Docker sorununda yeniden deneme, sonuçtan sonra bildirim |
| `pipeline` | Tek commit'in bütün imajlarda baştan sona testi |
| `upload` | Commit'in dosyalarını konteyner için paketleme |
| `artifacts` | Konteynerden dosya alma |
| `container`, `docker` | Konteyner trait'i ve `docker` komutuyla uygulaması |
| `config`, `local` | Adım dosyası ve yerel ayarlar |
| `init` | Örnek adım dosyası |
| `notify` | Bildirim komutu |
| `progress`, `report`, `dashboard` | Olaylar, satır çıktısı ve canlı ekran |
| `stats`, `html` | İstatistikler ve HTML rapor |
| `git`, `git_modes` | Commit okuma ve dışa çıkarma, Windows'un saklayamadığı dosya bilgileri |
| `store` | Sonuç, log, kilit |
| `process` | Süre sınırı ve durdurma ile alt süreç çalıştırma |

### Testler

```sh
cargo test                  # Docker gerekmez
docker pull alpine:3.20
cargo test -- --ignored     # gerçek Docker ile
```

`cargo test`, konteyner yerine geçen sahte bir çalıştırıcı ve sahte bir `docker` betiği kullanır. CI da yalnızca bunları çalıştırır.

## Sınırlar

- **macOS'ta yalnızca OrbStack ile denendi** (macOS 27.3, Apple M4, OrbStack'in Docker 29.8.2 motoru, `alpine:3.20` imajı). Geçen, kalan ve süresi dolan commit'ler, ağın kapalı olması, `/private/tmp` ve `/Volumes` altından salt okunur önbellek, Ctrl-C ve SIGTERM, ulaşılamayan Docker'dan sonra yeniden deneme ve `--tui` çalıştırıldı. **Docker Desktop denenmedi.** Colima da denenmedi. Aynı paketteki Intel sürümü Apple Silicon üzerinde Rosetta ile çalıştırıldı, gerçek bir Intel Mac'te denenmedi. Linux'ta Docker 29 ile çalıştırıldı.
- **Windows'ta gerçek Docker ile hiç denenmedi.** Testler GitHub'ın Windows Server 2022 makinesinde, `docker` yerine geçen sahte bir programla koşar. Programı orada elle kullanan olmadı. Docker Desktop, `cache` bağlamaları, `--tui`, renkler ve pencerenin kapatılması bu yüzden denenmedi.
- Windows'ta pencere kapatılınca konteynerleri silmek için birkaç saniye vardır, sonra Windows programı kapatır. Kalan konteyneri bir sonraki `watch`, `run` veya `clean` siler.
- Windows çalıştırma iznini ve sembolik bağlantıları saklayamaz. touchstone-ci ikisini git'ten okuyup konteynere doğru aktarır, satır sonlarını da değiştirmez. Adında Windows'un izin vermediği karakter olan (`a:b` gibi) dosyalar içeren commit test edilemez, saklanacak dosyalarda böyle bir ad uyarı verir.
- Windows'ta bir adımın betiği yaklaşık 32.000 karakterden uzun olamaz, çünkü komut satırının sınırı budur.
- Docker'ın kısa komutlarına 60 saniye, konteyner oluşturmaya 5 dakika tanınır. Bellek ve işlemcisi dolu bir Mac'te Docker bundan yavaş kalabilir, commit o zaman `error` olur. Geç oluşan konteyneri bir sonraki `watch`, `run` veya `clean` siler.
- Ağ kapalı olduğu için bağımlılık indiren testler çalışmaz. Bağımlılıkları içeren bir imaj hazırlayabilir, bağımlılıkları depoya koyabilir (`cargo vendor` gibi), yerel ayarlarda bir `cache` tanımlayabilir veya `network = "bridge"` yazabilirsiniz.
- `disk_mb` yazılmazsa disk kullanımı sınırlanmaz ve bir test Docker'ın diskini doldurabilir. Yazılırsa kullanım saniyede bir ölçülür, yani hızlı yazan bir adım sınırı kısa süre aşabilir. Test edilen dosyalar hesaba katılır, imajın tanımladığı birimler (volume) katılmaz. Docker'ın kendi seçeneği `--storage-opt size` kullanılmaz, çünkü denenen Docker 29 kurulumunda hata vermeden yok sayılıyor.
- Süresi dolan adımın süreci, ardından bir `always` veya `failure` adımı çalışırsa konteyner silinene kadar arkada sürebilir.
- `changed` yalnızca commit'in ilk ebeveynine göre farka bakar. `--latest-only` ile atlanan commit'lerin değişiklikleri sayılmaz.
- Saklanan dosyalarda sembolik bağlantılar ve özel dosyalar atlanır. `artifacts_mb` sınırı, dosyaları taşıyan tar arşivinin boyutuna uygulanır.
- `stats`, aynı adlı adımların betiği değişse de sonuçları birlikte sayar. Bu özellik gelmeden önceki çalışmalar istatistikte yoktur.
- `keep` veya `prune` ile sonucu silinen commit test edilmemiş gibi görünür, `rerun` onu bulamaz.
- Birden çok iş aynı anda çalışırken `--follow` çıktısının satırları karışır. Loglar karışmaz.
- Canlı ekranda kaydırma yoktur, sığmayan satırlar görünmez. Yalnızca o oturumun sonuçlarını gösterir.
- `init` şablonları birer başlangıçtır. Dört dilin her biri küçük, bağımlılıksız bir projeyle gerçek imajında bir kez denendi.
- Docker'ın yalıtımı bir sanal makine kadar güçlü değildir. Kötü niyetli kod için tek başına yeterli sayılmamalıdır.
- Adımlar konteynerin içinde yetkisiz root olarak çalışır. `apt-get` gibi yetki isteyen veya root ile çalışmayı reddeden araçlar sorun çıkarabilir.
- İmajda `sh` ve `sleep` bulunmalıdır. Konteynerde `.git` dizini ve alt modüller yoktur.
- Önbellek salt okunurdur. Kendi önbelleğine yazmak isteyen araçlar hata verebilir. Konteynerdeki root yetkisiz olduğu için yalnızca sahibinin okuyabildiği dosyalar Linux'ta okunamayabilir, OrbStack'te okunabildi. Belirli bir paket yöneticisiyle denenmedi.
- Bildirim komutu arka planda süreç başlatırsa (`&`) süre sınırı o süreci kapsamaz.
- Yeniden denemeler de sonuç vermezse commit `error` olarak kalır ve sıradakine geçilir. `touchstone-ci run <commit>` ile denenebilir. `run` ve `rerun` kendiliğinden yeniden denemez.
- Bir depoda aynı anda tek bir `watch`, `run` veya `rerun` çalışabilir. Paralellik bunların içindedir.
- Git geçmişi yeniden yazılır ve son görülen commit `git gc` ile silinirse aradaki commit'ler bulunamaz. Bu durumda uyarı yazılır ve yalnızca dalın ucu test edilir. Sırada beklerken silinen commit de uyarıyla atlanır.
- Dala birleştirilen (merge) bir dalın commit'leri de tek tek test edilir.
- Terminal kapanınca `watch` durur, `nohup` ile başlatılsa da böyledir. Açık kalması için `tmux` gibi bir araç kullanabilirsiniz.
- `keep` yazılmazsa eski sonuçlar kendiliğinden silinmez.
- `log` ve `list`, terminali bozabilecek kontrol karakterlerini `�` olarak gösterir, bu yüzden renkler `log --color` dışında görünmez. Ham log dosyada durur.

## Lisans

[Apache-2.0](LICENSE). Bağımlılıkların lisansları [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) dosyasındadır. Değişiklikler [CHANGELOG.md](CHANGELOG.md), güvenlik bildirimi [SECURITY.md](SECURITY.md) dosyasında anlatılır.
