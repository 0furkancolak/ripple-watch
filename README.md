# ripple-watch

Dosya değişince verdiğiniz komutu yeniden çalıştırır. `.gitignore` kurallarına uyar ve yeni çalışmadan önce, önceki çalışmanın süreç grubunun tamamını kapatır.

## Çalıştırma

```sh
cargo install --path .

ripple-watch cargo test
ripple-watch -w src -w Cargo.toml -- cargo run
ripple-watch -i '*.log' -i 'tmp/' -- sh -c 'make && ./app'
```

Komut doğrudan çalıştırılır, araya kabuk girmez. `&&`, `|` veya `*` gerekiyorsa `sh -c '...'` kullanabilirsiniz.

| Seçenek | Anlamı | Varsayılan |
| --- | --- | --- |
| `-w`, `--watch YOL` | İzlenecek dosya veya dizin, tekrarlanabilir | `.` |
| `-i`, `--ignore KALIP` | `.gitignore` söz diziminde ek kalıp, tekrarlanabilir | yok |
| `--debounce MS` | Son değişiklikten sonra beklenen sessiz süre | 100 |
| `--grace MS` | SIGTERM ile SIGKILL arasındaki süre | 5000 |

Bir Cargo projesinde `ripple-watch cargo run -q` çıktısı:

```text
[ripple-watch] running "cargo"
Hello, world!
[ripple-watch] command ended: exit status: 0
[ripple-watch] changed "/home/ben/demo/src/main.rs"
[ripple-watch] running "cargo"
Merhaba!
[ripple-watch] command ended: exit status: 0
```

Durum satırları stderr'e yazılır, komutun stdout'u temiz kalır. Ctrl-C, SIGTERM ve SIGHUP önce komutu kapatır, sonra programı bitirir. Çıkış kodu sinyalde `128 + sinyal numarası`, hatalı argümanda 2, diğer hatalarda 1 olur.

## Nasıl çalışır

- **İzleme:** `notify` kütüphanesi Linux'ta inotify, macOS'ta FSEvents kullanır. İzleme ilk çalışmadan önce başlar. Tek dosya izlenirken üst dizin dinlenir, böylece editörün dosyayı yenisiyle değiştirmesi izlemeyi koparmaz.
- **Yok sayma:** Öncelik sırası `-i` kalıpları, en yakından depo köküne doğru `.gitignore` dosyaları, `.git/info/exclude` ve genel git ayarıdır. `.git` her zaman yok sayılır. Değişen `.gitignore` hemen geçerli olur. `-i` kalıpları programın çalıştırıldığı dizine göredir ve `!kalıp` ile bir dosya geri alınabilir. `-w` ile açıkça verilen yolun kendisi yok sayılmaz.
- **Toplama:** Art arda gelen değişiklikler tek çalışmaya iner. Değişiklikler hiç durmazsa en fazla on sessiz süre kadar beklenir.
- **Kapatma:** Komut kendi süreç grubunda başlar. Yeni çalışmadan önce gruba SIGTERM, süre dolarsa SIGKILL gönderilir. Komut kendiliğinden bitmiş olsa bile arkada bıraktığı süreçler kapatılır.
- **Çalışırken gelen değişiklik:** Süren çalışma kapatılır ve yenisi başlar. Yalnızca yeni çalışma başlamadan önce olmuş değişiklikler ayrıca çalışma başlatmaz, çünkü yeni çalışma onları zaten görür.

## Geliştirme

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Sınırlar

- **macOS'ta denenmedi.** Kod `aarch64-apple-darwin` hedefi için clippy denetiminden geçti, ama program ve testler bir Mac'te çalıştırılmadı. Testler Linux'ta çalıştırıldı. Windows desteklenmez.
- Komut, izlenen ve yok sayılmayan bir dosyaya her çalışmada yazıyorsa sürekli yeniden başlar. O dosyayı `-i` ile dışarıda bırakabilirsiniz.
- `setsid` ile kendi oturumunu açan veya başka bir süreç grubuna geçen süreçler kapatılamaz. Başka kullanıcının yetkisiyle çalışan süreçler (örneğin `sudo`) de kapatılamayabilir, bu durumda uyarı yazılır.
- `ripple-watch` SIGKILL ile öldürülürse komutu kapatamaz.
- Komut klavyeden girdi alamaz, stdin boştur.
- Sembolik bağlantıyla bağlanan alt dizinler izlenmez. Bağlantının hedefini `-w` ile verebilirsiniz.
- İzlenen dizin silinir veya yenisiyle değiştirilirse program hata verip çıkar.
- Linux'ta yok sayılan alt dizinler de inotify sınırından yer kullanır. Çok büyük ağaçlarda `fs.inotify.max_user_watches` değerini artırmanız gerekebilir.
- Ağ dosya sistemlerinde başka makinelerin yaptığı değişiklikler bildirilmeyebilir.
- Submodule ve worktree dizinlerinde `.git/info/exclude` okunmaz.
