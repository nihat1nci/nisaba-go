<p align="center">
  <img src="docs/nisaba-gold.png" width="118" height="118" alt="Nisaba">
</p>

<h1 align="center">Nisaba — Universal Agent Maestro</h1>

<p align="center"><strong>Kod incelemesini planla, kanıtları sakla, ertesi gün kaldığın yerden devam et.</strong></p>
<p align="center">Codex CLI &nbsp; · &nbsp; Claude Code &nbsp; · &nbsp; Gemini CLI</p>
<p align="center"><a href="README.md">English</a> &nbsp;·&nbsp; <a href="#kurulum">Kurulum</a> &nbsp;·&nbsp; <a href="#ilk-inceleme">İlk inceleme</a> &nbsp;·&nbsp; <a href="SECURITY.md">Güvenlik</a></p>

Bir iade hatasını araştırıyorsun. Elinde bir işlev, iki test ve 1.900 satırlık günlük var. Hangi dosyadan başlayacaksın? Yetki değişikliğini kim inceleyecek? Yarın aynı konuya döndüğünde hangi kararı hatırlaman gerekecek?

**Nisaba, üç kodlama istemcisine ortak bir inceleme akışı getirir.** Maestro görevi rollere ayırır. Her adımın neye bağlı olduğunu ve nerede onay gerektiğini gösterir. Model çağırmadan yerel bir deneme yapabilirsin. Gerçek araç izinlerini, görev devrini ve model kullanımını istemcin yönetir.

| İhtiyaç | Nisaba ne yapar? |
| --- | --- |
| İncelemeyi planlamak | [Maestro](docs/maestro.md) görev sırasını ve bütçeleri gösterir. Denemeyi kaydedip kaldığın yerden sürdürebilirsin. |
| İlgili kodu bulmak | [Depo taraması](docs/repo.md) ilgili dosyaları ve olası testleri sıralar. |
| Bağlamı daraltmak | [Bağlam seçimi](docs/context.md) zorunlu kodu korur. Tekrarlanan günlük satırlarını kısaltır ve dışarıda kalan bölümleri gerekçesiyle bildirir. |
| Kararları hatırlamak | [Yerel bellek](docs/memory.md) onayladığın notları proje ve istemciye göre ayırır. Yalnızca sağladığın oturum metinlerini arar. |
| Bir yöntemi tekrar kullanmak | [Beceri incelemesi](docs/learning.md) önerilen değişikliği gösterir. Belirli bir sürümü onaylayabilir veya geri alabilirsin. |

## Kurulum

**[v2.0.0-rc.2 ön sürümü](https://github.com/nihat1nci/nisaba-go/releases/tag/v2.0.0-rc.2)** · [Windows x64 ZIP paketini indir](https://github.com/nihat1nci/nisaba-go/releases/download/v2.0.0-rc.2/Nisaba-v2.0.0-rc.2-windows-x64.zip) · [SHA-256 dosyası](https://github.com/nihat1nci/nisaba-go/releases/download/v2.0.0-rc.2/Nisaba-v2.0.0-rc.2-windows-x64.zip.sha256)

Windows 11 x64, 64 bit Windows PowerShell 5.1 veya PowerShell 7.4+ ve seçtiğin istemci gerekli. Python ve Rust çalışma bileşenleri pakette.

### GitHub kopyasından hızlı kurulum

**Kişisel sertifika veya ayrı bir Python kurulumu gerekmiyor.** Önce `nisaba-go` kopyasının kaynağını doğrula. İstemciyi kapatıp depo kökünde PowerShell aç. Var olan bir proje seç. İstemci adı `codex`, `claude` veya `gemini` olabilir.

```powershell
$client = 'codex'
$project = 'D:\Work\Example'
.\Connect-Nisaba.ps1 -Client $client -Workspace $project -Memory -Repository
```

Bu komut proje becerisini kurar ve yerel Rust çekirdeğine sekiz araç bağlar. `-Memory` yerel notları okuma, `-Repository` proje dosyalarını tarama izni verir. İstemediğin seçeneği çıkar. Her istemcinin notları ayrı tutulur. Not yazmak ve [beceri incelemesini](docs/learning.md) açmak ayrı izin gerektirir.

Komut ZIP ve kurucu özetlerini denetler. Kurucu imzalı dosya listesini doğrular. Yolları ve izinleri inceleyip kabul ediyorsan `YES` yaz. İptal edersen çıkarılan paket kalır, proje değişmez. Yerel bağlantı başarılıysa `Connection` alanında `ready` görünür. İstemciyi açıp proje güvenini ve MCP izinlerini ayrıca değerlendir. Windows çalıştırmayı engellerse dur. Sertifika yükleme veya güvenlik ayarlarını gevşetme.

**Codex ve Gemini aynı projede çalışacaksa** Gemini, Codex’in proje becerisini de görebilir. İlk kurulumda Codex komutuna `-Plugin` ekle. Bu seçenek yalnızca MCP bağlantısını kurar. Ardından [Codex eklentisini](integrations/codex/README.md#native-plugin-option) doğrulanmış paketten yükle. Böylece Gemini yalnızca kendi Nisaba becerisini görür. Claude ve Gemini için yukarıdaki komutu ilgili istemci adıyla çalıştır.

```powershell
$kit = "$env:LOCALAPPDATA\NisabaKits\v2.0.0-rc.2"
codex plugin marketplace add "$kit\integrations\codex"
codex plugin add nisaba-v2@nisaba-local
```

Mevcut proje becerisinden eklentiye geçmeden önce kaldırma ve yeniden kurulum adımlarını incele. Yönetilen dosyaları elle değiştirme.

### Yalnızca ZIP aldıysan

1. `nisaba-go` kopyasındaki [windows dizinini](windows/README.md) veya sana verilen ZIP’in bulunduğu klasörü aç. `Get-FileHash .\Nisaba-v2.0.0-rc.2-windows-x64.zip -Algorithm SHA256` sonucunu ayrı bir güvenilir kaynaktan aldığın özetle karşılaştır. Eşleşmiyorsa dur.
2. Windows ZIP’ini proje dışında yeni ve boş bir klasöre çıkar. İstemciyi kapat. PowerShell’i çıkardığın paketin kökünde aç. Yerel imza Windows’ta genel yayıncı güveni sağlamaz. Güvenlik ayarlarını değiştirme.
3. Proje yolunu mevcut bir klasörle değiştir. İstemci için `codex`, `claude` veya `gemini` seç.

```powershell
$project = 'D:\Work\Example'
$client = 'codex'
.\Install-Nisaba.ps1 -Client $client -Workspace $project -Action Preview
.\Install-Nisaba.ps1 -Client $client -Workspace $project
.\Install-Nisaba.ps1 -Client $client -Workspace $project -Action Doctor
```

Önizlemeyi oku. Yolları ve komutu kabul ediyorsan `YES` yaz. İstemciyi yeniden aç. Proje güvenini ve MCP iznini ayrıca değerlendir. Doctor yerel bağlantıyı denetler.

## İlk inceleme

Proje klasöründe aşağıdaki PowerShell örneğini çalıştır. Örnek, verilen yolu etiket olarak kullanır. Projeyi değiştirmeden yerleşik deneme sonuçlarıyla çalışır.

```powershell
$base = "$env:LOCALAPPDATA\Programs\Nisaba\v2.0.0-rc.2"
$entry = @('-I','-S','-B','-X','utf8',"$base\nisaba.py")
$task = '{"id":"review-17","revision":"r1","intent":"review","paths":["src/main.rs"]}'
$plan = $task | & "$base\nisaba-hermes\python.exe" @entry plan | ConvertFrom-Json
$run  = $task | & "$base\nisaba-hermes\python.exe" @entry simulate | ConvertFrom-Json
$plan.steps.role -join ' -> '
$run | Select-Object state, simulated, persisted
$run.snapshot.usage | Select-Object steps, agent_calls
```

Plan sırasıyla planlayıcı, uygulayıcı, güvenlik inceleyicisi, doğrulayıcı ve son inceleyiciyi gösterir. Deneme sonucunda `completed`, 5 adım ve 0 ajan çağrısı görmelisin. Gerçek bir sohbet sağlayıcı ücreti doğurabilir.

## Ölçülen sonuçlar

16 yerel örnekte `o200k_base` ile ölçülen toplam girdi 38.667 tokendan 15.509’a indi. Bu örneklerde azalma %59,9 oldu. Zorunlu uzun dosyanın 12.231 tokenı aynen korundu. Küçük görev 203 tokenda kaldı. Sonuçlar fatura, yanıt kalitesi ya da model hızı tahmini sağlamaz.

[Codex CLI](integrations/codex/README.md) 0.180.0-alpha.5 üzerinde sekiz araç App Server ile sınandı. [Claude Code](integrations/claude/README.md) 2.1.358 ve [Gemini CLI](integrations/gemini/README.md) 0.74.1 üzerinde istemci keşfi ve bağlantı, ayrıca aynı ayarlarla bağımsız yerel araç çağrıları sınandı. Canlı Codex testinde model `nisaba_plan` aracını çağırdı. İş kimliği, bağlama değeri ve beş rol yerel çekirdek sonucuyla eşleşti. Claude ve Gemini ile canlı model görüşmeleri ve diğer işletim sistemleri henüz doğrulanmadı.

## Denetim sende

Bellek ve depo taraması başlangıçta kapalı. Kurulumda `-Memory` ve `-Repository` seçeneklerini ihtiyaç duyduğunda ekle. Notlar ve yedekler şifrelenmez. Bir modelle paylaşacağın bağlamı gözden geçir. Merkezi sunucu, arka plan hizmeti ve otomatik eğitim yoktur.

İstemciyi kapat ve çıkarılan paketin dizinini aç. Hızlı kurulum kullandıysan önce `Set-Location "$env:LOCALAPPDATA\NisabaKits\v2.0.0-rc.2"` çalıştır. Aşağıdaki işlemlerden birini seç. Yükseltmede tutmak istediğin izinleri yeniden belirt.

```powershell
.\Install-Nisaba.ps1 -Client $client -Workspace $project -Action Upgrade
.\Install-Nisaba.ps1 -Client $client -Workspace $project -Action Rollback
.\Install-Nisaba.ps1 -Client $client -Workspace $project -Action Uninstall
```

Kaldırma önceki proje ayarlarını geri getirir. Paylaşılan çalışma ortamını, yedekleri ve kayıtları korur. [Ayrıntılı kurulum rehberi](integrations/README.windows.txt) · [Değişiklikler](CHANGELOG.md) · [Güvenlik](SECURITY.md)

Kaynak kod [Apache 2.0](LICENSE) lisanslıdır. Nisaba logosu ve marka işaretleri bu lisansın dışındadır. Yeniden kullanmak için ayrıca izin gerekir.
