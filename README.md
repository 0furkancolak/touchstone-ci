# touchstone-ci

Yerel git dallarını izler, gelen her commit'i ağsız ve sınırlı bir Docker konteynerinde test eder, commit başına log ve sonuç saklar.

Çalışma dizininize, index'inize ve dallarınıza dokunmaz. Testler, commit'in ayrı bir dizine çıkarılmış kopyasında çalışır.

## Çalıştırma

Gerekenler: Rust 1.89 veya üstü, git 2.31 veya üstü, `docker` komutu ve çalışan bir Docker.

```sh
cargo install --locked --path .
```

Test edilecek depoya bir `touchstone-ci.toml` koyabilirsiniz:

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
| `touchstone-ci watch [--branch DAL]...` | Yeni commit'leri bekler ve sırayla test eder. `--branch` birden çok kez verilebilir, verilmezse o an seçili olan dal izlenir. |
| `touchstone-ci run [COMMIT] [--follow]` | Tek bir commit'i hemen test eder, varsayılan `HEAD`. `--follow` adımların çıktısını canlı gösterir. |
| `touchstone-ci list [--limit SAYI] [--json]` | Geçmiş sonuçları yeniden eskiye listeler. |
| `touchstone-ci status [COMMIT]` | Bir commit'in sonucunu yazar ve çıkış koduyla bildirir. |
| `touchstone-ci log [COMMIT]` | Bir commit'in logunu yazar. Kısa kimlik, dal adı veya `HEAD~1` verilebilir. |
| `touchstone-ci prune --keep SAYI [--dry-run]` | En yeni SAYI sonuç dışındakileri loglarıyla siler. `--dry-run` yalnızca silinecekleri gösterir. |
| `touchstone-ci clean` | Zorla kapatılmış bir touchstone-ci'dan kalan konteynerleri siler. |

Bütün komutlar `--repo YOL` seçeneğini, `watch` ve `run` ayrıca `--config DOSYA` seçeneğini kabul eder.

`run` komutunun çıkış kodları: `0` geçti, `1` test başarısız veya süre doldu, `2` testler çalıştırılamadı, `130` durduruldu. `watch` durdurulduğunda `0` ile çıkar, testlerin sonucu çıkış kodunu etkilemez. Başlatılamazsa kod `2` olur.

`status` komutunun çıkış kodları: `0` geçti, `1` test başarısız veya süre doldu, `2` testler çalıştırılamadı, `3` henüz sonuç yok (test edilmedi, sürüyor veya yarıda kesildi).

`watch` için ek seçenekler:

- `--latest-only`: Birden çok commit birlikte gelirse yalnızca en yenisi test edilir.
- `--retries SAYI` ve `--retry-wait SANİYE`: Docker sorunu yüzünden `error` alan commit yeniden denenir. Varsayılan 3 deneme ve ilk beklemede 10 saniyedir, bekleme her denemede ikiye katlanır (en çok 5 dakika). Başarısız testler yeniden denenmez.
- `--interval SANİYE`: Dallara bakma aralığı, varsayılan 2.

Durdurmak için Ctrl-C yeterlidir. Ctrl-\, `kill` (SIGTERM) ve terminalin kapanması (SIGHUP) da aynı temizliği yapar ve aynı çıkış kodlarını verir.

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
```

Bilinmeyen alanlar ve aralık dışındaki değerler hata verir.

### Yerel ayarlar

Ana makineye dokunan ayarlar ayrı bir dosyada, `.git/touchstone-ci/local.toml` içinde durur ve isteğe bağlıdır:

```toml
[notify]
run = 'echo "$TOUCHSTONE_CI_COMMIT $TOUCHSTONE_CI_RESULT $TOUCHSTONE_CI_SECONDS" >> results.txt'
timeout_seconds = 10

[[cache]]
source = "/home/ben/paketler"
target = "/cache/paketler"
```

- `notify`, her sonuçtan sonra **kendi bilgisayarınızda** `sh -c` ile çalışır. Commit kimliğini, sonucu (`passed`, `failed`, `timed-out`, `error`, `list --json` ile aynı yazım) ve süreyi ortam değişkeni olarak alır. `.git/touchstone-ci` dizininde başlar. Süresi dolarsa durdurulur, hatası yalnızca uyarı olarak yazılır ve CI sonucunu değiştirmez. Ctrl-C ile durdurulan çalışmalar için çalışmaz.
- `cache`, bir dizini konteynere salt okunur bağlar. Ağ kapalıyken önceden indirilmiş bağımlılıkları kullanmak içindir. `/`, ev dizininin tamamı, `~/.ssh` ve Docker'ın soketini içeren dizinler gibi kaynaklar reddedilir.

Bu ayarlar `touchstone-ci.toml` içine yazılamaz. O dosya deponun parçasıdır ve bir `git pull` onu değiştirebilir, `.git` altındaki dosyayı ise hiçbir commit değiştiremez. Commit başlığı da bildirim komutuna bilerek verilmez, çünkü onu commit'i yazan kişi belirler.

## Nasıl çalışır

1. `watch`, dalların ucuna 2 saniyede bir bakar. İlk çalıştırmada yalnızca konumu kaydeder, eski commit'leri test etmez. Sonraki çalıştırmalarda kaldığı yerden devam eder, yani kapalıyken gelen commit'ler de test edilir.
2. Commit, geçici bir index ile `.git/touchstone-ci/work` altında yeni bir dizine çıkarılır.
3. İmaj yerelde yoksa `docker pull` ile indirilir. Konteyner ağsız, yetkisiz (`--cap-drop ALL`, `no-new-privileges`) ve bellek, işlemci, süreç sayısı sınırlarıyla oluşturulur. Dosyalar `/workspace` içine kopyalanır, bilgisayarınızdan hiçbir dizin bağlanmaz. Tek istisna, yerel ayarlarda sizin yazdığınız salt okunur önbelleklerdir.
4. Adımlar aynı konteynerde sırayla `sh -c` ile çalışır. İlk başarısız adımda durulur.
5. Konteyner ve geçici dizin her durumda silinir: başarı, hata, zaman aşımı, Ctrl-C ve diğer durdurma sinyalleri.

Konteynerler, deponun yolunu taşıyan `touchstone-ci.owner` etiketiyle işaretlenir ve yalnızca bu etiketi taşıyanlar silinir. touchstone-ci zorla kapatılırsa (`kill -9`) kalan konteyneri bir sonraki `watch`, `run` veya `clean` temizler. Bunların hiçbiri çalıştırılmazsa, başlamış konteyner adım sürelerinin toplamı artı 5 dakika sonunda kendiliğinden kapanır ve silinir.

Sonuçlar `.git/touchstone-ci/runs/<commit>/` altında `result.toml` ve `log.txt` olarak durur. Aynı commit yeniden test edilirse eski sonucun yerini yenisi alır.

`touchstone-ci.toml` test edilen commit'ten değil, çalışma dizininden ve yalnızca başlangıçta okunur. Böylece bir commit kendi sınırlarını gevşetemez. Dosyayı değiştirdikten sonra `watch` komutunu yeniden başlatmanız gerekir.

### Kod düzeni

| Modül | Konu |
| --- | --- |
| `watch` | Yeni commit'leri bulur, sıraya koyar |
| `tester` | Docker sorununda yeniden deneme, sonuçtan sonra bildirim |
| `pipeline` | Tek commit'in baştan sona testi |
| `container`, `docker` | Konteyner trait'i ve `docker` komutuyla uygulaması |
| `config`, `local` | Adım dosyası ve yerel ayarlar |
| `notify` | Bildirim komutu |
| `git` | Commit okuma ve dışa çıkarma |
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

- **macOS'ta denenmedi.** Kod Apple Silicon hedefi için `cargo check` denetiminden geçiyor, ama orada çalıştırılmadı. Gerçek Docker testleri Linux'ta, Docker 29 ile çalıştırıldı.
- Ağ kapalı olduğu için bağımlılık indiren testler çalışmaz. Bağımlılıkları içeren bir imaj hazırlayabilir, bağımlılıkları depoya koyabilir (`cargo vendor` gibi), yerel ayarlarda bir `cache` tanımlayabilir veya `network = "bridge"` yazabilirsiniz.
- Disk kullanımı sınırlanmaz. Bir test, Docker'ın diskini doldurabilir.
- Docker'ın yalıtımı bir sanal makine kadar güçlü değildir. Kötü niyetli kod için tek başına yeterli sayılmamalıdır.
- Adımlar konteynerin içinde yetkisiz root olarak çalışır. `apt-get` gibi yetki isteyen veya root ile çalışmayı reddeden araçlar sorun çıkarabilir.
- İmajda `sh` ve `sleep` bulunmalıdır. Konteynerde `.git` dizini ve alt modüller yoktur.
- Önbellek salt okunurdur. Kendi önbelleğine yazmak isteyen araçlar hata verebilir. Konteynerdeki root yetkisiz olduğu için yalnızca sahibinin okuyabildiği dosyalar da okunamayabilir. Belirli bir paket yöneticisiyle denenmedi.
- Bildirim komutu arka planda süreç başlatırsa (`&`) süre sınırı o süreci kapsamaz.
- Yeniden denemeler de sonuç vermezse commit `error` olarak kalır ve sıradakine geçilir. `touchstone-ci run <commit>` ile denenebilir. `run` kendiliğinden yeniden denemez. Beklerken diğer dallar da bekler.
- Commit'ler ve dallar sırayla test edilir, paralel çalışma yoktur. Bir depoda aynı anda tek bir `watch` veya `run` çalışabilir.
- Git geçmişi yeniden yazılır ve son görülen commit `git gc` ile silinirse aradaki commit'ler bulunamaz. Bu durumda uyarı yazılır ve yalnızca dalın ucu test edilir. Sırada beklerken silinen commit de uyarıyla atlanır.
- Dala birleştirilen (merge) bir dalın commit'leri de tek tek test edilir.
- Terminal kapanınca `watch` durur, `nohup` ile başlatılsa da böyledir. Açık kalması için `tmux` gibi bir araç kullanabilirsiniz.
- Eski sonuçlar kendiliğinden silinmez, `prune` komutunu sizin çalıştırmanız gerekir.
- `log` ve `list`, terminali bozabilecek kontrol karakterlerini `�` olarak gösterir, bu yüzden renkler görünmez. Ham log dosyada durur.
