<div align="center">

<img src="assets/logo/logo.svg" width="112" alt="">

<h1>Ripple Watch</h1>

Dosyalar değişince komutunuzu yeniden çalıştırır, her seferinde önce bir öncekinin geride bıraktığı süreçleri kapatır.

[Web sitesi](https://ripple-watch.nafru.com/) | [İndirme](https://github.com/0furkancolak/ripple-watch/releases/latest) | [Destek](https://github.com/sponsors/nafrucom)

[English](README.md) | Türkçe | [Deutsch](README.de.md)

[![Sürüm](https://img.shields.io/github/v/release/0furkancolak/ripple-watch)](https://github.com/0furkancolak/ripple-watch/releases/latest)
[![CI](https://github.com/0furkancolak/ripple-watch/actions/workflows/ci.yml/badge.svg)](https://github.com/0furkancolak/ripple-watch/actions/workflows/ci.yml)
[![Lisans](https://img.shields.io/badge/Lisans-Apache--2.0-blue)](LICENSE)

</div>

![Ripple Watch bir Python betiğini çalıştırıyor, değişen dosyayı fark edip betiği yeniden çalıştırıyor ve iki çalışmayı özetliyor](docs/ekran.png)

## Neden

Kaydet, terminale geç, yukarı ok, Enter. Bu gün boyu tekrarlanıyor. Bir izleyici bu işi devralabilir, ama komut sunucu başlatıyorsa eski süreç arkada kalıp portu dolu tutabiliyor. İzlenen bir dosyaya yazan komut ise sonsuz döngüye giriyor.

Ripple Watch her çalışmadan önce bir öncekinin süreç grubunun tamamını, alt süreçleriyle birlikte kapatır. Kendini tetikleyen komutu da fark eder, dosyanın adını yazar ve yavaşlar.

## Özellikler

- **Portu boşaltır.** Yenisi başlamadan önce eski sunucu ve alt süreçleri kapanmış olur.
- **`.gitignore` kurallarına uyar.** Derleme çıktıları ve düzenleyicilerin geçici dosyaları çalışma başlatmaz. `--explain` bir yolun neden izlendiğini ya da izlenmediğini söyler.
- **Değişiklikleri toplar.** Art arda yapılan kayıtlar tek çalışmaya iner.
- **Değişen dosyaları komuta verir.** `{path}` her dosyayı ayrı bir argüman olarak, araya kabuk girmeden yazar.
- **Tek dosyada birden çok kural.** Testler, belgeler ve bir sunucu `ripple-watch.toml` üzerinden yan yana ya da belirli bir sırayla çalışabilir.
- **Çalışma sürerken ne olacağını siz seçersiniz.** Değişiklik komutu yeniden başlatır, bitmesini bekler ya da yok sayılır. `--reload-signal` sunucuya yalnızca yeniden yükleme sinyali gönderir.
- **Sonuca göre davranır.** Başarı veya hata sonrası komutlar, süre sınırı, yalnızca hatada görünen çıktı ve JSON satırları olarak olaylar.

## Kurulum

**macOS ve Linux**, [Homebrew](https://brew.sh) ile:

```sh
brew install 0furkancolak/tap/ripple-watch
```

**Windows**, [Scoop](https://scoop.sh) ile:

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install ripple-watch
```

**Kurulum dosyaları ve arşivler** [son sürümün sayfasındadır](https://github.com/0furkancolak/ripple-watch/releases/latest):

| Sistem | Dosya |
| --- | --- |
| Windows (x86_64) | `-setup.exe`, yalnızca sizin kullanıcınız için kurar ve programı `PATH` değerine ekler |
| Debian ve Ubuntu (x86_64) | `.deb` |
| Diğer Linux sistemleri (x86_64, glibc 2.35 veya yenisi) | `.tar.gz` |

Mac paketi imzalı ve Apple onaylıdır. Windows dosyaları imzasızdır, elle indirdiğiniz dosyayı ilk açışınızda Windows uyarır. İndirdiğiniz dosyanın bozulmadığını aynı sayfadaki `SHA256SUMS` ile denetleyebilirsiniz.

**Kaynaktan** kurmak için Rust 1.91 veya yenisi gerekir:

```sh
git clone https://github.com/0furkancolak/ripple-watch
cd ripple-watch
cargo install --locked --path .
```

## Hızlı başlangıç

```sh
ripple-watch cargo test                          # her değişiklikte testleri çalıştırır
ripple-watch -w src -- cargo run                 # yalnızca src dizinini izler, programı yeniden başlatır
ripple-watch --exts rs -- rustfmt {path}         # yalnızca değişen dosyayı biçimlendirir
ripple-watch -- sh -c 'make && ./app'            # && ve | için kabuk kullanır
ripple-watch --explain target/debug              # bu yol neden izlenmiyor?
ripple-watch init                                # ilk ripple-watch.toml dosyasını yazar
```

`ripple-watch run` bu dosyadaki bütün kuralları başlatır, `ripple-watch check` dosyada hata arar. Bir kural şöyle görünür:

```toml
[[rule]]
name = "test"
watch = ["src", "tests"]
exts = ["rs"]
command = ["cargo", "test"]
```

Terminalde tek tuş yeterlidir:

| Tuş | İşi |
| --- | --- |
| Enter | Komutu hemen yeniden çalıştırır |
| `p` | Duraklatır, ikinci basışta sürdürür |
| `s` | Son çalışmaları özetler |
| `c` | Terminali temizler |
| `q` | Komutu kapatıp çıkar |

## Sınırlar

- **Windows'ta değişen dosyanın adı kod sayılabilir.** `cmd`, `%RIPPLE_WATCH_CHANGED_PATHS%` değerini komutun metnine yazar. Adında `&` olan bir dosya böylece komut çalıştırabilir. Argüman olarak verilen `{path}` güvenlidir.
- `ssh`, `eval` veya `find -exec` gibi argümanını kod sayan programlara `{path}` vermek hiçbir sistemde güvenli değildir.
- Komut klavyeden girdi alamaz.
- macOS ve Linux'ta `setsid` gibi yollarla başka gruba geçen süreçler kapatılamaz.
- Döngü tespiti zamanlamaya dayalı bir tahmindir. Süresi çok değişen bir komutun döngüsü fark edilmeyebilir.
- Dizinlere giden sembolik bağlantılar izlenmez. Hedeflerini `-w` ile verebilirsiniz.
- Değişen `ripple-watch.toml` ancak program yeniden başlatılınca geçerli olur.
- `--notify` bildiriminin ekranda gerçekten göründüğü henüz doğrulanmadı, `--poll` da gerçek bir ağ diskinde denenmedi.
- **Windows'ta henüz elle kullanılmadı.** Testler orada GitHub'ın Windows Server 2022 makinesinde koşar. Mac paketinin Intel bölümü yalnızca Rosetta ile açılıp sürümüne bakılarak denendi, gerçek bir Intel Mac'te kullanılmadı.

Ağ diskleri, çok büyük ağaçlar ve Windows'ta eksik olanlar da [tam listededir](docs/usage.tr.md#sınırlar).

## Belgeler

- [Kullanım kılavuzu](docs/usage.tr.md): bütün seçenekler, ayar dosyası, tuşlar, değişen yollar, kancalar, Windows, çıkış kodları, nasıl çalıştığı ve sınırların tam listesi.
- [Değişiklikler](CHANGELOG.md) (İngilizce)
- [Güvenlik](SECURITY.md) (İngilizce)

## Katkı

Hataları ve önerilerinizi [issue](https://github.com/0furkancolak/ripple-watch/issues) olarak yazabilirsiniz. Değişiklik göndermeden önce `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` ve `cargo test --locked` komutlarının temiz geçmesi beklenir. Güvenlik sorunları herkese açık bir issue olarak yazılmamalıdır, nasıl özel olarak bildirileceği [SECURITY.md](SECURITY.md) dosyasındadır.

## Destek

Ripple Watch ücretsizdir. İşinize yarıyorsa [GitHub Sponsors](https://github.com/sponsors/nafrucom) üzerinden destek olabilirsiniz, olmasanız da bütün özellikler ücretsiz kalır.

## Lisans

[Apache-2.0](LICENSE). Programın içindeki kütüphanelerin lisansları [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) dosyasındadır.

Geliştiren: [Nafru](https://nafru.com). Diğer konular için [iletişim sayfasını](https://nafru.com/tr/iletisim) kullanabilirsiniz.
