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
| `--no-default-ignores` | Editör geçici dosyalarını ve `.DS_Store` dosyasını da izler | kapalı |
| `--debounce MS` | Son değişiklikten sonra beklenen sessiz süre | 100 |
| `--grace MS` | SIGTERM ile SIGKILL arasındaki süre | 5000 |

Uzun seçeneklerde değer `--watch=src` biçiminde de yazılabilir.

Bir Cargo projesinde `ripple-watch cargo run -q` çıktısı:

```text
[ripple-watch] running cargo run -q
Hello, world!
[ripple-watch] command ended: exit status: 0
[ripple-watch] changed "/home/ben/demo/src/main.rs"
[ripple-watch] running cargo run -q
Merhaba!
[ripple-watch] command ended: exit status: 0
```

Durum satırları stderr'e yazılır, komutun stdout'u temiz kalır. Ctrl-C, Ctrl-\\, SIGTERM ve SIGHUP önce komutu kapatır, sonra programı bitirir. Çıkış kodları:

- Sinyalle kapanınca `128 + sinyal numarası`, örneğin Ctrl-C için 130.
- Hatalı argümanda 2.
- İzleme başlatılamaz veya sürdürülemezse 1, örneğin izlenen yol yoksa.

Komutun hata vermesi veya hiç başlatılamaması (örneğin adı yanlış yazılmışsa) programı bitirmez. Durum yazılır ve sonraki değişiklik beklenir.

## Nasıl çalışır

- **İzleme:** `notify` kütüphanesi Linux'ta inotify, macOS'ta FSEvents kullanır. İzleme ilk çalışmadan önce başlar. Linux'ta yok sayılan dizinler hiç izlenmez, okunamayan dizinler için uyarı yazılır ve devam edilir. Tek dosya izlenirken üst dizin dinlenir, böylece editörün dosyayı yenisiyle değiştirmesi izlemeyi koparmaz.
- **Yok sayma:** Öncelik sırası `-i` kalıpları, en yakından depo köküne doğru `.gitignore` dosyaları, `.git/info/exclude` ve genel git ayarıdır. `.git` her zaman yok sayılır. Değişen `.gitignore` hemen geçerli olur, bozuk satırlar uyarıyla atlanır. `-i` kalıpları programın çalıştırıldığı dizine göredir ve `!kalıp` ile bir dosya geri alınabilir. `-w` ile açıkça verilen yolun kendisi yok sayılmaz.
- **Varsayılan olarak yok sayılanlar:** Editörlerin bıraktığı geçici dosyalar çalışma başlatmaz. Bu kalıplar `.gitignore` dosyalarından önce gelir. Tamamını `--no-default-ignores` ile, tek bir kalıbı örneğin `-i '!*~'` ile kapatabilirsiniz.
  - vim: `.*.sw[l-px]`, `.sw[l-px]` (`.swp`, `.swo`, `.swx` gibi takas dosyaları) ve `4913`
  - yedekler: `*~`
  - emacs: `.#*` ve `#*#`
  - macOS: `.DS_Store`
- **Toplama:** Art arda gelen değişiklikler tek çalışmaya iner. Değişiklikler hiç durmazsa en fazla on sessiz süre kadar beklenir.
- **Kapatma:** Komut kendi süreç grubunda başlar. Yeni çalışmadan önce gruba SIGTERM, süre dolarsa SIGKILL gönderilir. Komut kendiliğinden bitmiş olsa bile arkada bıraktığı süreçler kapatılır.
- **Çalışırken gelen değişiklik:** Süren çalışma kapatılır ve yenisi başlar. Yalnızca yeni çalışma başlamadan önce olmuş değişiklikler ayrıca çalışma başlatmaz, çünkü yeni çalışma onları zaten görür. Bildirim geç gelirse (macOS'ta olabilir) dosyanın değişme zamanı çalışmanın başlangıcıyla karşılaştırılır. Böylece kapanırken dosya yazan bir komut kendini sonsuza dek yeniden başlatmaz.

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
- Çalıştırılan komut argümanlarıyla birlikte ekrana yazılır. Parola gibi gizli değerleri argüman yerine ortam değişkeniyle verebilirsiniz.
- Komut klavyeden girdi alamaz, stdin boştur.
- Sembolik bağlantıyla bağlanan alt dizinler izlenmez. Bağlantının hedefini `-w` ile verebilirsiniz.
- İzlenen dizin ya da üst dizinlerinden biri silinir, taşınır veya yenisiyle değiştirilirse program en geç yaklaşık bir saniyede hata verip çıkar.
- Kapanırken yazılan dosyanın bildirimi yeni çalışmadan 2 saniyeden de geç gelirse ya da dosya sistemi değişme zamanını yalnızca saniye olarak tutuyorsa fazladan bir çalışma başlayabilir. Bu koruma gerçek FSEvents gecikmesiyle denenmedi.
- Linux'ta izlenen dizinin üstündeki bir `.gitignore` veya genel git ayarı değişip bir dizin yok sayılmaktan çıkarsa, o dizin program yeniden başlatılınca izlenir. Sonradan okunabilir yapılan dizinler için de aynısı geçerlidir.
- Linux'ta izlenen her dizin inotify sınırından yer kullanır. Çok büyük ağaçlarda `fs.inotify.max_user_watches` değerini artırmanız gerekebilir.
- Ağ dosya sistemlerinde başka makinelerin yaptığı değişiklikler bildirilmeyebilir. Sunucunun saati gerideyse, çalışma başladıktan sonraki ilk 2 saniyedeki değişiklikler gözden kaçabilir.
- Submodule ve worktree dizinlerinde `.git/info/exclude` okunmaz.
