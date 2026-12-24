Nisaba v2.0.0-rc.2 | Windows x64 | Özel beta

Windows PowerShell 5.1 (64 bit) veya PowerShell 7.4+ ve seçtiğiniz istemci
gerekir. Kurum politikanız yerel betiğe izin vermiyorsa durun. Yetki, güven
ve güvenlik ayarlarını değiştirmeyin. Linux ve macOS doğrulanmadı.
Python, Rust veya derleyici kurmanız gerekmez.

Önce ZIP'in SHA-256 değerini ayrı, güvenilir sürüm kaydıyla karşılaştırın.
Uyuşmazlıkta paketi açmayın. Doğruladığınız ZIP'i projenin dışında yeni,
boş bir yerel klasöre açın. Kurucuyu ve içerikleri birlikte saklayın.

  Get-FileHash .\Nisaba-v2.0.0-rc.2-windows-x64.zip -Algorithm SHA256

Açılan klasörde proje yolunu değiştirin. Yalnızca bir satırı çalıştırın.

  .\Install-Nisaba.ps1 -Client codex  -Workspace 'D:\Work\Example'
  .\Install-Nisaba.ps1 -Client claude -Workspace 'D:\Work\Example'
  .\Install-Nisaba.ps1 -Client gemini -Workspace 'D:\Work\Example'

Kurucu imzalı dosya listesini ve SHA-256 değerlerini yerel olarak doğrular.
Sabitlenmiş beta imzası genel yayıncı güveni veya zaman damgası sağlamaz.
Önizlemede yolları ve MCP komutunu inceleyin. Projeye güveniyorsanız ve
değişiklikleri kabul ediyorsanız YES yazın. Diğer yanıtlar iptal eder.
İstemciyi yeniden açın. Proje ve MCP iznini istemcide ayrıca onaylayın.
Proje dosyaları makineye özgüdür. Ortak depoya eklemeyin.

Varsayılan kurulum, proje becerisini ve yerel MCP sunucusunu ekler.
Bellek ve depo taraması kapalıdır. İsterseniz -Memory ve -Repository ekleyin.
Claude ve Gemini'de -Memory yerine -SharedMemory aynı projenin Codex bellek
alanına erişir. -Plugin yalnızca MCP yapılandırır. İsteğe bağlı eklentiyi
istemciden ayrıca kurun. Her istemcinin integrations altındaki README.md
dosyasında istemci komutları vardır. -Approve yalnızca onaylanmış otomasyon
içindir. İstemcideki güven kararını değiştirmez.

Aynı komuta ekleyebileceğiniz seçenekler

  -Action Preview       Yazmadan kurulum planını gösterir.
  -Action Doctor        Etkin kayıt, proje ve çekirdek bağlantısını sınar.
  -Action Upgrade       Bu doğrulanmış sürüme geçer. İstediğiniz seçenekleri
                        yeniden belirtin. Belirtmedikleriniz kapanır.
  -Action Rollback      Son yükseltmeden önceki dosyaları ve kaydı yükler.
  -Action Uninstall     İlk yapılandırmayı geri yükler, yönetilen beceriyi kaldırır.

Değiştirilmiş dosyalar varsa işlem durur. Yedekleri inceleyin. Sürüm klasörü
%LOCALAPPDATA%\Programs\Nisaba\v2.0.0-rc.2, kayıtlar ve yedekler
%LOCALAPPDATA%\Nisaba altındadır. Notlar ve yedekler şifrelenmez.
Kaldırma ortak çalışma zamanını ve yerel verileri korur. Tüm yönetilen
projeleri kaldırıp istemcileri kapattıktan sonra isterseniz şu komutla
çalışma zamanını aynı dizinde bir yedeğe taşıyın. Disk alanı geri kazanılmaz.

  .\Install-Nisaba.ps1 -RetireRuntime

Çekirdek çevrimdışı çalışır. Model sağlayıcısı bağlantı, hesap ve ücret
gerektirebilir. Kurucu model çağırmaz ve otomatik güncelleme yapmaz.
Bileşen listesi rust-core.cdx.json, lisanslar rust-notices.txt, LICENSE,
LICENSES.txt ve nisaba-hermes içindeki LICENSE dosyalarındadır.
