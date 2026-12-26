<p align="center"><img src="assets/logo/logo.svg" width="160" alt="ripple-watch logosu: suya düşen bir sayfa ve çevresinde yayılan halkalar"></p>

# ripple-watch

[English](README.en.md)

Dosya değişince verdiğiniz komutu veya ayar dosyasındaki kuralları yeniden çalıştırır. `.gitignore` kurallarına uyar ve yeni çalışmadan önce, önceki çalışmanın süreç grubunun tamamını kapatır.

## Kurulum

**macOS ve Linux**, [Homebrew](https://brew.sh) ile. Mac paketi Apple Silicon ve Intel işlemcide çalışır:

```sh
brew install 0furkancolak/tap/ripple-watch
```

**Windows**, [Scoop](https://scoop.sh) ile:

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install ripple-watch
```

Kurulum dosyaları [son sürümün sayfasında](https://github.com/0furkancolak/ripple-watch/releases/latest): Windows için `-setup.exe`, Debian ve Ubuntu için `.deb`. Windows dosyası imzasız olduğu için ilk açılışta uyarı çıkar.

**Paketten:** [Releases](https://github.com/0furkancolak/ripple-watch/releases) sayfasından sisteminize uygun arşivi ve `SHA256SUMS` dosyasını indirebilirsiniz. macOS (Apple Silicon ve Intel), Linux (x86_64, glibc 2.35 veya yenisi) ve Windows (x86_64) için paket vardır. Arşivi açtıktan sonra programı `PATH` içindeki bir dizine kopyalayabilirsiniz:

```sh
mkdir -p ~/.local/bin
cp ripple-watch-*/ripple-watch ~/.local/bin/
ripple-watch --version
```

Mac paketi imzalı ve Apple onaylıdır. Windows paketi imzasızdır, elle indirilirse Windows ilk açılışta uyarır.

**Kaynaktan:** [Rust](https://rustup.rs) 1.91 veya yenisi gerekir. Repo dizininde:

```sh
cargo install --locked --path .
```

## Çalıştırma

```sh
ripple-watch cargo test
ripple-watch -w src -w Cargo.toml -- cargo run
ripple-watch -i '*.log' -i 'tmp/' -- sh -c 'make && ./app'
ripple-watch --exts rs,toml --on-busy queue --clear cargo test
```

Komut doğrudan çalıştırılır, araya kabuk girmez. `&&`, `|` veya `*` gerekiyorsa `sh -c '...'`, Windows'ta `cmd /c "..."` kullanabilirsiniz.

**Neyin izleneceği**

| Seçenek | Anlamı | Varsayılan |
| --- | --- | --- |
| `-w`, `--watch YOL` | İzlenecek dosya veya dizin, tekrarlanabilir | `.` |
| `-i`, `--ignore KALIP` | `.gitignore` söz diziminde ek kalıp, tekrarlanabilir | yok |
| `--exts LİSTE` | Yalnızca bu uzantılardaki dosyalar, örneğin `rs,toml` | hepsi |
| `--events LİSTE` | Yalnızca bu tür değişiklikler: `create`, `remove`, `change` | hepsi |
| `--no-default-ignores` | Editör geçici dosyalarını ve `.DS_Store` dosyasını da izler | kapalı |
| `--wait-for-removed` | İzlenen dizin silinirse çıkmaz, geri gelmesini bekler | kapalı |
| `--poll MS` | Sistem bildirimi yerine dosyalara bu aralıkla bakar, ağ diskleri için (en az 50) | kapalı |

**Ne zaman ve nasıl çalışacağı**

| Seçenek | Anlamı | Varsayılan |
| --- | --- | --- |
| `--on-busy KİP` | Komut çalışırken gelen değişiklikte ne olacağı: `restart`, `queue`, `ignore` | `restart` |
| `--postpone` | İlk çalışma için bir değişiklik bekler | kapalı |
| `--debounce MS` | Son değişiklikten sonra beklenen sessiz süre | 100 |
| `--signal AD` | Komutu kapatmak için gönderilen sinyal: `HUP`, `INT`, `QUIT`, `KILL`, `USR1`, `USR2`, `TERM`, `WINCH` | `TERM` |
| `--grace MS` | Bu sinyal ile SIGKILL arasındaki süre | 5000 |
| `--timeout MS` | Bundan uzun süren çalışmayı kapatır ve başarısız sayar | yok |
| `--reload-signal AD` | Komutu yeniden başlatmak yerine ona bu sinyali gönderir | yok |
| `--clear` | Her çalışmadan önce terminali temizler, çıktı dosyaya gidiyorsa bir şey yapmaz | kapalı |
| `--no-placeholders` | `{path}`, `{dir}` ve `{name}` komuta olduğu gibi gider | kapalı |

**Çalışma bitince**

| Seçenek | Anlamı | Varsayılan |
| --- | --- | --- |
| `--on-success BETİK` | Komut 0 ile bitince `sh -c` ile çalışır | yok |
| `--on-failure BETİK` | Komut başka biçimde bitince, zaman aşımında veya hiç başlatılamazsa çalışır | yok |
| `--notify` | Her başarısızlıkta ve ardından gelen ilk başarıda masaüstü bildirimi gösterir | kapalı |
| `--quiet` | Komutun çıktısını yalnızca başarısız olursa gösterir | kapalı |

**`run` ile de kullanılabilenler**

| Seçenek | Anlamı |
| --- | --- |
| `--list` | Hiçbir şey çalıştırmadan izlenen dosyaları yazar |
| `--explain YOL` | Bir yolun neden izlendiğini veya izlenmediğini yazar |
| `--summary` | Çıkarken son çalışmaların özetini yazar |
| `--json YOL` | Olayları bu dosyaya satır satır JSON olarak ekler, `-` standart çıktıdır |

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

### Ayar dosyası

Birden çok komut için kuralları `ripple-watch.toml` dosyasına yazabilirsiniz. `ripple-watch init` projeye uygun bir ilk dosya oluşturur, var olan dosyaya dokunmaz.

```toml
order = "parallel"            # ya da "sequential"

[[rule]]
name = "test"
watch = ["src", "tests"]
exts = ["rs"]
command = ["cargo", "test"]

[[rule]]
name = "docs"
watch = ["docs"]
on-busy = "queue"
command = "make html && echo hazır"
on-failure = "echo \"kod: $RIPPLE_WATCH_EXIT_CODE\""
```

```sh
ripple-watch run              # bütün kurallar
ripple-watch run docs         # yalnızca adı verilenler
ripple-watch run --config baska/kurallar.toml
ripple-watch check            # hiçbir şey çalıştırmadan yolları, kalıpları ve programları denetler
```

- Liste olarak yazılan komut doğrudan, metin olarak yazılan `sh -c` ile (Windows'ta `cmd /c` ile) çalışır. Kancalar için de aynısı geçerlidir.
- Yollar ve komutlar ayar dosyasının dizinine göredir.
- Anahtarlar uzun seçeneklerin adını taşır: `watch`, `ignore`, `exts`, `events`, `wait-for-removed`, `poll`, `on-busy`, `postpone`, `debounce`, `signal`, `grace`, `timeout`, `reload-signal`, `clear`, `on-success`, `on-failure`, `notify`, `quiet`. `--no-` ile başlayanların karşılığı `default-ignores = false` ve `placeholders = false` olur. Bilinmeyen anahtar hatadır.
- `parallel` kipinde kurallar birbirini beklemez, her çıktı satırının başına kuralın adı yazılır. Adlar terminalde renklidir, `NO_COLOR` ile renk kapatılabilir.
- `sequential` kipinde aynı anda tek komut çalışır ve sıra dosyadaki sıradır. Bir komutun başarısız olması sonrakileri durdurmaz. Daha önceki bir kuralın çalışması gerekirse sonraki kuralın süren komutu kapatılır ve sırası gelince yeniden başlar, böylece sondaki bir sunucu derlemeyi engellemez. `queue` ve `ignore` kullanan kuralın komutu ise bitene kadar beklenir.
- `run`, `init`, `check` ve `completions` yalnızca ilk sözcükse alt komuttur. Aynı adlı bir programı `ripple-watch -- run` ile çalıştırabilirsiniz.

### Klavye

Terminalde tek tuş yeterlidir:

| Tuş | İşi |
| --- | --- |
| Enter | Hemen yeniden çalıştırır, süren çalışmayı `--on-busy` ne olursa olsun kapatır |
| `p` | Duraklatır, değişiklikler birikir. İkinci basışta birikenler için bir kez çalışır |
| `s` | Son 20 çalışmanın başarı sayısını, ortanca süresini ve süre eğilimini gösterir |
| `c` | Terminali temizler |
| `q` | Komutu kapatıp 0 koduyla çıkar |
| `h` | Tuşları gösterir |

### Komut çalışırken gelen değişiklik

- `restart`: Süren çalışma kapatılır, yenisi başlar.
- `queue`: Süren çalışma biter, ardından bir kez daha çalışır. Hiç bitmeyen bir sunucu bu kipte yeniden başlamaz.
- `ignore`: Değişiklik atılır.

Komutun arkada bıraktığı süreçler onu meşgul saymaz, çalışmanın ardından gelen kanca ise sayar.

`--reload-signal HUP` ile çalışan bir sunucu kapatılmadan yeniden yüklenir. Sinyal yalnızca komutun kendisine gider, alt süreçlerine gitmez. Komut o sırada çalışmıyorsa başlatılır. Yalnızca `restart` ile birlikte kullanılabilir.

### Değişen yollar

Komut, çalışmaya neden olan yolları `RIPPLE_WATCH_CHANGED_PATHS` ortam değişkeninde alır. Her satırda bir tam yol bulunur.

```sh
ripple-watch --postpone --exts rs -- sh -c 'echo "$RIPPLE_WATCH_CHANGED_PATHS"'
```

- İlk çalışmada ve değişiklik yokken Enter'a basıldığında liste boştur. Silinen yollar da listede yer alır.
- Yarıda kesilen çalışmanın yolları sonraki çalışmanın listesine eklenir.
- Liste 32 KiB ile sınırlıdır. Sığmayan yol, satır sonu içeren ad veya kaçırılmış bildirim varsa `RIPPLE_WATCH_TRUNCATED=1` olur.

Değişen dosyalar komuta argüman olarak da verilebilir:

```sh
ripple-watch --exts rs -- rustfmt {path}
ripple-watch --exts md -- sh -c 'wc -w "$@"' sh {path}
```

- `{path}` tam yol, `{dir}` dizini, `{name}` dosya adıdır. Yer tutuculu argüman her dosya için bir kez yazılır, aynı sonuçlar tekrarlanmaz.
- Değerler kabuktan geçmez, bu yüzden boşluk veya `$(...)` içeren adlar zarar veremez. Yer tutucu `sh -c` gibi bir yorumlayıcının koduna yazılırsa program başlamaz ve doğrusunu gösterir.
- Yalnızca var olan dosyalar verilir. Verilecek dosya yoksa komut çalışmaz, ilk çalışma da bir değişiklik bekler. Enter son dosyaları yeniden verir.
- macOS'un varsayılan kabuğu zsh, `echo {name} > dosya` satırındaki `{name}` sözcüğünü yönlendirmenin parçası sayar ve programa iletmez. Çıktıyı yönlendirirken yer tutucuyu tırnak içinde yazabilirsiniz: `echo '{name}' > dosya`.

### Kancalar

`--on-success` ve `--on-failure` betikleri değişen yolları aynı değişkenlerden, sonucu `RIPPLE_WATCH_EXIT_CODE` ve `RIPPLE_WATCH_DURATION_MS` değişkenlerinden alır. Sinyalle biten komutun kodu `128 + sinyal numarası`, zaman aşımınınki 124, başlatılamayan komutunki 127 olur. Değişiklik yüzünden yarıda kesilen çalışmanın kancası çalışmaz. Kanca da kendi süreç grubundadır, yeni çalışmadan önce kapatılır ve `--timeout` ona da uygulanır.

### İzlenen dosyaları görmek

```text
$ ripple-watch --list -w src
src/main.rs
$ ripple-watch --explain target/debug
target/debug: ignored, target matches "target/" in /home/ben/demo/.gitignore
```

`--explain` yol izleniyorsa 0, izlenmiyorsa 1 koduyla biter.

### JSON olayları

`--json olaylar.jsonl` her olay için bir satır ekler: `started`, `ended`, `reloaded` ve `hook-ended`. Argümanlar bu dosyaya da yazılmaz.

```json
{"time_ms":1766650000000,"rule":"test","event":"started","program":"cargo","changed":["/home/ben/demo/src/main.rs"],"truncated":false}
{"time_ms":1766650001200,"rule":"test","event":"ended","result":"failed","exit_code":101,"duration_ms":1200}
```

`result` şunlardan biridir: `succeeded`, `failed`, `timed-out`, `not-started`, `stopped`. Komutun stdout'u ile karışmaması için `--json -` ile `--quiet` birlikte kullanılabilir.

### Kabuk tamamlama

```sh
ripple-watch completions bash > ~/.local/share/bash-completion/completions/ripple-watch
ripple-watch completions fish > ~/.config/fish/completions/ripple-watch.fish
ripple-watch completions zsh > DİZİN/_ripple-watch   # DİZİN, $fpath içinde olmalıdır
```

### Windows

Metin olarak yazılan komutları ve kancaları Windows'un kendi kabuğu `cmd` çalıştırır, bu yüzden söz dizimi farklıdır ve komut tek satıra sığmalıdır:

```toml
[[rule]]
name = "docs"
watch = ["docs"]
command = 'make html && echo hazır'
on-failure = 'echo kod: %RIPPLE_WATCH_EXIT_CODE%'
```

- **Değişen yollar kod sayılabilir.** `cmd`, `%RIPPLE_WATCH_CHANGED_PATHS%` değerini komutun metnine yazar. Adında `&` olan bir dosya böylece komut çalıştırabilir. Güvenli yol, dosyaları `{path}` ile argüman olarak vermek veya değişkeni programın içinden okumaktır, örneğin PowerShell'de `$env:RIPPLE_WATCH_CHANGED_PATHS`. `set RIPPLE_WATCH_CHANGED_PATHS` de değeri güvenle gösterir.
- `npm` gibi `.cmd` veya `.bat` dosyaları uzantısız adıyla çalışır.
- **Kapatma:** SIGTERM yerine süreç grubuna Ctrl+Break gider, `--grace` süresi dolunca kalan her şey kapatılır. Komutun başlattığı bütün süreçler bir iş nesnesinde (job object) durur, bu yüzden ripple-watch öldürülse bile geride süreç kalmaz.
- `--signal` yalnızca `TERM` (Ctrl+Break) ve `KILL` alır. Windows'ta yeniden yükleme sinyali olmadığı için `--reload-signal` hata verir.

### Çıkış

Durum satırları stderr'e yazılır, komutun stdout'u temiz kalır. Ctrl-C, Ctrl-\\, SIGTERM ve SIGHUP önce komutu kapatır, sonra programı bitirir. Çıkış kodları:

- Sinyalle kapanınca `128 + sinyal numarası`, örneğin Ctrl-C için 130.
- Windows'ta Ctrl+C için 130, Ctrl+Break için 149.
- `q` ile 0.
- Hatalı argümanda, hatalı ayar dosyasında veya `check` sorun bulursa 2.
- İzleme başlatılamaz veya sürdürülemezse 1, örneğin izlenen yol yoksa. Kurallardan birinde bu olursa hepsi kapatılır.

Komutun hata vermesi veya hiç başlatılamaması (örneğin adı yanlış yazılmışsa) programı bitirmez. Durum yazılır ve sonraki değişiklik beklenir.

## Nasıl çalışır

- **İzleme:** `notify` kütüphanesi Linux'ta inotify, macOS'ta FSEvents, Windows'ta ReadDirectoryChangesW kullanır. İzleme ilk çalışmadan önce başlar. Linux'ta yok sayılan dizinler hiç izlenmez, okunamayan dizinler için uyarı yazılır ve devam edilir. macOS'ta kendi okunamayan dizinlerinizdeki değişiklikler de bildirilir. Tek dosya izlenirken üst dizin dinlenir, böylece editörün dosyayı yenisiyle değiştirmesi izlemeyi koparmaz.
- **Yok sayma:** Öncelik sırası `-i` kalıpları, en yakından depo köküne doğru `.gitignore` dosyaları, `.git/info/exclude` ve genel git ayarıdır. `.git` her zaman yok sayılır. Değişen `.gitignore` hemen geçerli olur, bozuk satırlar uyarıyla atlanır. Git deposunda `core.ignorecase` açıksa (macOS'ta genellikle açıktır) bu dosyalardaki kalıplarda git gibi büyük küçük harf ayrımı yapılmaz. `-i` kalıpları programın çalıştırıldığı dizine göredir ve `!kalıp` ile bir dosya geri alınabilir. `-w` ile açıkça verilen yolun kendisi yok sayılmaz.
- **Varsayılan olarak yok sayılanlar:** Editörlerin bıraktığı geçici dosyalar çalışma başlatmaz. Bu kalıplar `.gitignore` dosyalarından önce gelir. Tamamını `--no-default-ignores` ile, tek bir kalıbı örneğin `-i '!*~'` ile kapatabilirsiniz.
  - vim: `.*.sw[l-px]`, `.sw[l-px]` (`.swp`, `.swo`, `.swx` gibi takas dosyaları), `.*.swpx`, `.swpx` ve `4913`
  - yedekler: `*~`
  - emacs: `.#*` ve `#*#`
  - macOS: `.DS_Store`
- **Toplama:** Art arda gelen değişiklikler tek çalışmaya iner. Değişiklikler hiç durmazsa en fazla on sessiz süre kadar beklenir.
- **Yoklama:** `--poll` ile dosyaların boyutu, zamanları ve inode numarası bir önceki bakışla karşılaştırılır. Her çalışmadan hemen önce de bakılır, böylece sunucu saatinin yanlış olması sonucu değiştirmez. Okunamayan dizinin dosyaları silinmiş sayılmaz.
- **Olay türü:** `--events` sistemin bildirdiği türe bakmaz. Dosyanın önceden bilinip bilinmediğini ve şimdi var olup olmadığını karşılaştırır. Bu yüzden geçici dosya üzerinden kaydeden editörler de `change` sayılır. Yeniden adlandırma bir `remove` ve bir `create` olur.
- **Kurallar:** Her kural kendi iş parçacığında ve kendi izleyicisiyle çalışır.
- **Döngü koruması:** Komut izlenen bir dosyaya her çalışmada yazıyorsa kendini yeniden başlatır. Art arda altı çalışma, başlangıçtan hep aynı süre sonra ve aynı dosyayla bölünürse bundan şüphelenilir. Her seferinde başka adla dosya oluşturan komutlarda bu sayı ondur. Sonraki çalışma 1 saniye bekletilir. Bu sırada komut çalışmadığı için gelen bir değişiklik sizden gelmiş demektir ve bekleme hemen biter. Döngü sürerse dosyanın adını ve uygun `-i` kalıbını (kurallarda `ignore` ayarını) söyleyen bir uyarı yazılır, bekleme her seferinde iki katına çıkar ve 30 saniyede durur. Kancaların, yeniden yükleme sinyalinin ve birbirini tetikleyen kuralların oluşturduğu döngüler de böyle yakalanır.
- **Kapatma:** Komut kendi süreç grubunda başlar. Yeni çalışmadan önce gruba SIGTERM (veya `--signal` ile seçilen), süre dolarsa SIGKILL gönderilir. Komut kendiliğinden bitmiş olsa bile arkada bıraktığı süreçler kapatılır. Windows'taki karşılığı [Windows](#windows) başlığındadır.
- **Kaybolmayan değişiklik:** Yalnızca yeni çalışma başlamadan önce olmuş değişiklikler ayrıca çalışma başlatmaz, çünkü o çalışma onları zaten görür. Bildirim geç gelirse (macOS'ta olabilir) dosyanın değişme zamanı çalışmanın başlangıcıyla karşılaştırılır. Böylece kapanırken dosya yazan bir komut kendini sonsuza dek yeniden başlatmaz.

## Geliştirme

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Paketleme ve yayın adımları [docs/YAYIN.md](docs/YAYIN.md) dosyasındadır, değişiklikler [CHANGELOG.md](CHANGELOG.md) dosyasında tutulur. Güvenlik sorunlarını [SECURITY.md](SECURITY.md) dosyasındaki yolla bildirebilirsiniz.

## Sınırlar

- **macOS'ta denenenler:** Testler ve program macOS 27.3, Apple M4 üzerinde çalıştırıldı. FSEvents ile izleme, süreçlerin kapatılması, sözde terminalde tuşlar, Ctrl-Z ve arka plan, bash 3.2 ile tamamlama ve zsh tamamlamasının yüklenmesi denendi. Büyük küçük harf ayrımı yapan bir APFS diski, başka bir kullanıcının okunamayan dizinleri, fish ve hazır paketin kurulumu denenmedi. Aynı paketteki Intel sürümü Apple Silicon üzerinde Rosetta ile çalıştırıldı, gerçek bir Intel Mac'te denenmedi.
- **Windows'ta denenenler:** Testler GitHub'ın Windows Server 2022 makinesinde koşar, programı orada elle kullanan olmadı. Süreçlerin kapatılması, `cmd`, dosya bildirimleri, yoklama ve konsolda tuşlar denendi. Konsol penceresinin kapatılması, renkler ve ekranın temizlenmesi **denenmedi**.
- **Windows'ta olmayanlar:** `--reload-signal`, `TERM` ve `KILL` dışındaki sinyaller, PowerShell için tamamlama betiği ve Git Bash penceresinde (mintty) tek tuşlar. Windows Terminal, PowerShell ve `cmd` pencerelerinde tuşlar çalışır.
- Windows'ta izlenen bir dizinin üst dizinleri program çalışırken taşınamaz veya yeniden adlandırılamaz, programın başlatıldığı dizin de silinemez.
- Windows'ta UTF-8 olmayan komut çıktısındaki Türkçe harfler, `parallel` kipte ve `--quiet` ile konsolda `�` olarak görünür.
- **Masaüstü bildiriminin ekranda göründüğü doğrulanmadı.** `--notify` Linux'ta `notify-send`, macOS'ta `osascript`, Windows'ta `powershell.exe` programını çağırır. Testler sahte bir programla yapıldı. macOS'ta gerçek `osascript`, Windows'ta gerçek PowerShell de çağrıldı, ama bildirimin görünüp görünmediğine bakılmadı.
- **Gerçek bir ağ diski denenmedi.** `--poll` yerel diskte, sistem bildirimleri kapalıyken denendi. Zamanı yalnızca saniye olarak tutan bir dosya sisteminde, aynı saniyede ve aynı boyutta yapılan ikinci değişiklik görülmeyebilir.
- Yoklama her seferinde bütün ağacı gezer. Büyük ağaçlarda aralığı artırmanız gerekebilir.
- Ayar dosyası çalışırken değişirse kurallar yenilenmez, programı yeniden başlatmanız gerekir. `run` ile kural seçenekleri komut satırından değiştirilemez.
- Paralel kipte komutlar terminale doğrudan yazmaz. Çoğu program bu durumda kendi rengini kapatır, satır sonu gelmeden de çıktı görünmez. `clear` bütün kuralların çıktısını temizler.
- `--quiet` çıktının en fazla son 1-2 MiB'ını saklar. Hiç bitmeyen veya yarıda kesilen komutun çıktısı gösterilmez.
- Yer tutucu denetimi yaygın yorumlayıcıları tanır. `ssh`, `eval` veya `find -exec` gibi argümanını kod sayan başka programlara dosya adı vermek güvenli değildir.
- `jq '{name}'` gibi yer tutucuya benzeyen argümanlar için `--no-placeholders` gerekir.
- `--reload-signal` komut sinyali karşılamaya hazır olmadan giderse komutu kapatabilir. Sonraki değişiklik onu yeniden başlatır.
- Fish tamamlaması izlenen komuttan sonra da ripple-watch seçeneklerini önerir. Kural adları tamamlanmaz.
- JSON dosyası kendiliğinden küçülmez veya döndürülmez.
- Döngü koruması zamanlamaya bakan bir tahmindir. Süresi çok değişen komutların döngüsü geç fark edilebilir veya hiç fark edilmeyebilir. Çok yüklü bir bilgisayarda kısa komutlarda da bu olabilir. Her çalışmayı aynı anda bölen başka bir program da döngü sayılabilir.
- `--exts` kullanılırken izlenen dizinin dışına taşınan bir dizin çalışma başlatmaz.
- Linux ve macOS'ta `setsid` ile kendi oturumunu açan veya başka bir süreç grubuna geçen süreçler kapatılamaz. Başka kullanıcının yetkisiyle çalışan süreçler (örneğin `sudo`) de kapatılamayabilir, bu durumda uyarı yazılır.
- Linux ve macOS'ta `ripple-watch` SIGKILL ile öldürülürse komutu kapatamaz.
- Durum satırlarında yalnızca program adı görünür. Argümanlar gizli değer içerebileceği için yazılmaz.
- Komut klavyeden girdi alamaz, stdin boştur. Terminalde bastığınız tuşları ripple-watch okur.
- Sembolik bağlantıyla bağlanan alt dizinler izlenmez. Bağlantının hedefini `-w` ile verebilirsiniz.
- İzlenen dizin ya da üst dizinlerinden biri silinir, taşınır veya yenisiyle değiştirilirse program en geç yaklaşık bir saniyede hata verip çıkar. `--wait-for-removed` ile bekler, ancak program başlarken dizin yine de var olmalıdır.
- Kapanırken yazılan dosyanın bildirimi yeni çalışmadan 2 saniyeden de geç gelirse ya da dosya sistemi değişme zamanını yalnızca saniye olarak tutuyorsa fazladan bir çalışma başlayabilir. Bu tekrarlanırsa döngü koruması yavaşlatır. Kapanırken yazma gerçek FSEvents ile denendi ve fazladan çalışma başlamadı. 2 saniyeyi aşan gecikme ise yalnızca bildirimleri bilerek geciktiren bir test kaynağıyla denendi.
- Linux'ta izlenen dizinin üstündeki bir `.gitignore` veya genel git ayarı değişip bir dizin yok sayılmaktan çıkarsa, o dizin program yeniden başlatılınca izlenir. Sonradan okunabilir yapılan dizinler için de aynısı geçerlidir.
- Linux'ta izlenen her dizin inotify sınırından yer kullanır. Çok büyük ağaçlarda `fs.inotify.max_user_watches` değerini artırmanız gerekebilir.
- Ağ dosya sistemlerinde başka makinelerin yaptığı değişiklikler bildirilmeyebilir, bunun için `--poll` vardır. Yoklama kullanılmazken sunucunun saati gerideyse, çalışma başladıktan sonraki ilk 2 saniyedeki değişiklikler gözden kaçabilir.
- Submodule ve worktree dizinlerinde `.git/info/exclude` okunmaz.

## Lisans

[Apache-2.0](LICENSE). Programın içindeki kütüphanelerin lisansları [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) dosyasındadır.
