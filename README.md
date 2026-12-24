# ripple-watch

Dosya değişince verdiğiniz komutu yeniden çalıştırır. `.gitignore` kurallarına uyar ve yeni çalışmadan önce, önceki çalışmanın süreç grubunun tamamını kapatır.

## Çalıştırma

```sh
cargo install --path .

ripple-watch cargo test
ripple-watch -w src -w Cargo.toml -- cargo run
ripple-watch -i '*.log' -i 'tmp/' -- sh -c 'make && ./app'
ripple-watch --exts rs,toml --on-busy queue --clear cargo test
```

Komut doğrudan çalıştırılır, araya kabuk girmez. `&&`, `|` veya `*` gerekiyorsa `sh -c '...'` kullanabilirsiniz.

| Seçenek | Anlamı | Varsayılan |
| --- | --- | --- |
| `-w`, `--watch YOL` | İzlenecek dosya veya dizin, tekrarlanabilir | `.` |
| `-i`, `--ignore KALIP` | `.gitignore` söz diziminde ek kalıp, tekrarlanabilir | yok |
| `--exts LİSTE` | Yalnızca bu uzantılardaki dosyalar, örneğin `rs,toml` | hepsi |
| `--no-default-ignores` | Editör geçici dosyalarını ve `.DS_Store` dosyasını da izler | kapalı |
| `--wait-for-removed` | İzlenen dizin silinirse çıkmaz, geri gelmesini bekler | kapalı |
| `--on-busy KİP` | Komut çalışırken gelen değişiklikte ne olacağı: `restart`, `queue`, `ignore` | `restart` |
| `--postpone` | İlk çalışma için bir değişiklik bekler | kapalı |
| `--debounce MS` | Son değişiklikten sonra beklenen sessiz süre | 100 |
| `--grace MS` | SIGTERM ile SIGKILL arasındaki süre | 5000 |
| `--clear` | Her çalışmadan önce terminali temizler, çıktı dosyaya gidiyorsa bir şey yapmaz | kapalı |

Uzun seçeneklerde değer `--watch=src` biçiminde de yazılabilir.

Bir Cargo projesinde `ripple-watch cargo run -q` çıktısı:

```text
[ripple-watch] running cargo
Hello, world!
[ripple-watch] command ended: exit status: 0 after 1.2s
[ripple-watch] changed "/home/ben/demo/src/main.rs"
[ripple-watch] running cargo
Merhaba!
[ripple-watch] command ended: exit status: 0 after 480.3ms
```

Terminalde Enter'a basarak komutu hemen yeniden çalıştırabilirsiniz. Süren çalışma varsa `--on-busy` ne olursa olsun kapatılır.

### Komut çalışırken gelen değişiklik

- `restart`: Süren çalışma kapatılır, yenisi başlar.
- `queue`: Süren çalışma biter, ardından bir kez daha çalışır. Hiç bitmeyen bir sunucu bu kipte yeniden başlamaz.
- `ignore`: Değişiklik atılır.

Komutun arkada bıraktığı süreçler onu meşgul saymaz.

### Değişen yollar

Komut, çalışmaya neden olan yolları `RIPPLE_WATCH_CHANGED_PATHS` ortam değişkeninde alır. Her satırda bir tam yol bulunur.

```sh
ripple-watch --postpone --exts rs -- sh -c 'echo "$RIPPLE_WATCH_CHANGED_PATHS"'
```

- İlk çalışmada ve değişiklik yokken Enter'a basıldığında liste boştur. Silinen yollar da listede yer alır.
- Yarıda kesilen çalışmanın yolları sonraki çalışmanın listesine eklenir.
- Liste 32 KiB ile sınırlıdır. Sığmayan yol, satır sonu içeren ad veya kaçırılmış bildirim varsa `RIPPLE_WATCH_TRUNCATED=1` olur.

Durum satırları stderr'e yazılır, komutun stdout'u temiz kalır. Ctrl-C, Ctrl-\\, SIGTERM ve SIGHUP önce komutu kapatır, sonra programı bitirir. Çıkış kodları:

- Sinyalle kapanınca `128 + sinyal numarası`, örneğin Ctrl-C için 130.
- Hatalı argümanda 2.
- İzleme başlatılamaz veya sürdürülemezse 1, örneğin izlenen yol yoksa.

Komutun hata vermesi veya hiç başlatılamaması (örneğin adı yanlış yazılmışsa) programı bitirmez. Durum yazılır ve sonraki değişiklik beklenir.

## Nasıl çalışır

- **İzleme:** `notify` kütüphanesi Linux'ta inotify, macOS'ta FSEvents kullanır. İzleme ilk çalışmadan önce başlar. Linux'ta yok sayılan dizinler hiç izlenmez, okunamayan dizinler için uyarı yazılır ve devam edilir. Tek dosya izlenirken üst dizin dinlenir, böylece editörün dosyayı yenisiyle değiştirmesi izlemeyi koparmaz.
- **Yok sayma:** Öncelik sırası `-i` kalıpları, en yakından depo köküne doğru `.gitignore` dosyaları, `.git/info/exclude` ve genel git ayarıdır. `.git` her zaman yok sayılır. Değişen `.gitignore` hemen geçerli olur, bozuk satırlar uyarıyla atlanır. `-i` kalıpları programın çalıştırıldığı dizine göredir ve `!kalıp` ile bir dosya geri alınabilir. `-w` ile açıkça verilen yolun kendisi yok sayılmaz.
- **Varsayılan olarak yok sayılanlar:** Editörlerin bıraktığı geçici dosyalar çalışma başlatmaz. Bu kalıplar `.gitignore` dosyalarından önce gelir. Tamamını `--no-default-ignores` ile, tek bir kalıbı örneğin `-i '!*~'` ile kapatabilirsiniz.
  - vim: `.*.sw[l-px]`, `.sw[l-px]` (`.swp`, `.swo`, `.swx` gibi takas dosyaları), `.*.swpx`, `.swpx` ve `4913`
  - yedekler: `*~`
  - emacs: `.#*` ve `#*#`
  - macOS: `.DS_Store`
- **Toplama:** Art arda gelen değişiklikler tek çalışmaya iner. Değişiklikler hiç durmazsa en fazla on sessiz süre kadar beklenir.
- **Döngü koruması:** Komut izlenen bir dosyaya her çalışmada yazıyorsa kendini yeniden başlatır. Art arda altı çalışma, başlangıçtan hep aynı süre sonra ve aynı dosyayla bölünürse bundan şüphelenilir. Her seferinde başka adla dosya oluşturan komutlarda bu sayı ondur. Sonraki çalışma 1 saniye bekletilir. Bu sırada komut çalışmadığı için gelen bir değişiklik sizden gelmiş demektir ve bekleme hemen biter. Döngü sürerse dosyanın adını ve uygun `-i` kalıbını söyleyen bir uyarı yazılır, bekleme her seferinde iki katına çıkar ve 30 saniyede durur.
- **Kapatma:** Komut kendi süreç grubunda başlar. Yeni çalışmadan önce gruba SIGTERM, süre dolarsa SIGKILL gönderilir. Komut kendiliğinden bitmiş olsa bile arkada bıraktığı süreçler kapatılır.
- **Kaybolmayan değişiklik:** Yalnızca yeni çalışma başlamadan önce olmuş değişiklikler ayrıca çalışma başlatmaz, çünkü o çalışma onları zaten görür. Bildirim geç gelirse (macOS'ta olabilir) dosyanın değişme zamanı çalışmanın başlangıcıyla karşılaştırılır. Böylece kapanırken dosya yazan bir komut kendini sonsuza dek yeniden başlatmaz.

## Geliştirme

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Sınırlar

- **macOS'ta denenmedi.** Kod `aarch64-apple-darwin` hedefi için clippy denetiminden geçti, ama program ve testler bir Mac'te çalıştırılmadı. Testler Linux'ta çalıştırıldı. Windows desteklenmez.
- Döngü koruması zamanlamaya bakan bir tahmindir. Süresi çok değişen komutların döngüsü geç fark edilebilir veya hiç fark edilmeyebilir. Her çalışmayı aynı anda bölen başka bir program da döngü sayılabilir.
- `--exts` kullanılırken izlenen dizinin dışına taşınan bir dizin çalışma başlatmaz.
- `setsid` ile kendi oturumunu açan veya başka bir süreç grubuna geçen süreçler kapatılamaz. Başka kullanıcının yetkisiyle çalışan süreçler (örneğin `sudo`) de kapatılamayabilir, bu durumda uyarı yazılır.
- `ripple-watch` SIGKILL ile öldürülürse komutu kapatamaz.
- Durum satırlarında yalnızca program adı görünür. Argümanlar gizli değer içerebileceği için yazılmaz.
- Komut klavyeden girdi alamaz, stdin boştur. Terminalde yazdıklarınızı ripple-watch okur.
- Sembolik bağlantıyla bağlanan alt dizinler izlenmez. Bağlantının hedefini `-w` ile verebilirsiniz.
- İzlenen dizin ya da üst dizinlerinden biri silinir, taşınır veya yenisiyle değiştirilirse program en geç yaklaşık bir saniyede hata verip çıkar. `--wait-for-removed` ile bekler, ancak program başlarken dizin yine de var olmalıdır.
- Kapanırken yazılan dosyanın bildirimi yeni çalışmadan 2 saniyeden de geç gelirse ya da dosya sistemi değişme zamanını yalnızca saniye olarak tutuyorsa fazladan bir çalışma başlayabilir. Bu tekrarlanırsa döngü koruması yavaşlatır. Geç bildirim yalnızca Linux'ta, bildirimleri bilerek geciktiren bir test kaynağıyla denendi, gerçek FSEvents ile denenmedi.
- Linux'ta izlenen dizinin üstündeki bir `.gitignore` veya genel git ayarı değişip bir dizin yok sayılmaktan çıkarsa, o dizin program yeniden başlatılınca izlenir. Sonradan okunabilir yapılan dizinler için de aynısı geçerlidir.
- Linux'ta izlenen her dizin inotify sınırından yer kullanır. Çok büyük ağaçlarda `fs.inotify.max_user_watches` değerini artırmanız gerekebilir.
- Ağ dosya sistemlerinde başka makinelerin yaptığı değişiklikler bildirilmeyebilir. Sunucunun saati gerideyse, çalışma başladıktan sonraki ilk 2 saniyedeki değişiklikler gözden kaçabilir.
- Submodule ve worktree dizinlerinde `.git/info/exclude` okunmaz.
