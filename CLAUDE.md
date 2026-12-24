# Proje kuralları

Görev tanımı [TASK.md](TASK.md) dosyasında. Kullanıcıyla Türkçe konuşulur.

## Kapsam
- İşin özünü yapan, gerçekten çalışan en küçük sürüm. Sahte veri, boş fonksiyon veya `todo!()` yok.
- Komut satırı yeterliyse öyle kalır. Canlı ekran gerekiyorsa `ratatui`. GPUI, web arayüzü ve veritabanı yok.
- Eksik bırakılan her şey README'de "Sınırlar" başlığında açıkça yazılır.

## Düzen
- Tek crate, `edition = "2024"`, `publish = false`. `Cargo.lock` commit edilir.
- `src/main.rs` yalnızca argümanları okur ve çağırır; mantık konuya göre modüllerde durur.
- Uçtan uca testler `tests/` altında. Birim testleri `src/<modül>/tests.rs` gibi ayrı dosyada, kodun arasında değil.
- Bağımlılık az tutulur; standart kütüphane yetiyorsa eklenmez.

## Okunaklılık
- Kısa ve tek işi olan fonksiyonlar, açıklayıcı adlar. Sihirli indeks yerine enum ya da sabit, konumsal `bool` yerine enum.
- Çözülmesi gereken sıkıştırılmış ifade yok. Yorum yalnızca kodun gösteremediği nedeni anlatır.
- Kod ve yorumlar İngilizce, README Türkçe. README: ne yapar, çalıştırma örneği, nasıl çalışır, sınırlar.
- Uzun tire kullanılmaz. Türkçe metin emir kipiyle yazılmaz ("çalıştırabilirsiniz").

## Hata ve güvenlik
- Kullanıcı girdisi ve ağdan gelen veri doğrulanır, boyutu sınırlanır. `unwrap()` yalnızca testlerde.
- Sunucular varsayılan olarak `127.0.0.1` dinler. Gizli değerler loga veya ekrana yazılmaz.
- Testler dış internete çıkmaz ve sabit port kullanmaz (port 0).

## Platform
- Program macOS'ta (Apple Silicon) kullanılacak, geliştirme ve CI Linux'ta. İkisinde de derlenmeli.
- Platforma özgü kod ayrı modülde durur. macOS'ta denenemeyen kısım README'de "denenmedi" diye yazılır.

## Bitti sayılması için
1. `cargo fmt --check`
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo test`
4. Program gerçekten çalıştırılıp çıktısı görülür.
