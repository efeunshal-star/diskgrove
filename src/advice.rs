//! What a file or folder is, and whether it is wise to delete it.
//!
//! Rules only speak about places they know. No rule means no mark, which is
//! not a promise that something is safe to delete.
use crate::lang::{pick, t, tf, Text};
use crate::scan::{Node, NodePath};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Level {
    /// Red: deleting breaks Windows or loses personal data.
    Keep,
    /// Yellow: belongs to a program of a known publisher.
    Known,
    /// Grey: belongs to some program, but not one from the list.
    Unknown,
    /// Green: may be deleted to free space.
    Clean,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Advice {
    pub level: Level,
    pub name: String,
    pub text: String,
}

use Level::*;

/// (pattern, also applies to what is inside, level, name, explanation)
///
/// Patterns start below the drive letter, in lower case. `*` stands for one
/// whole name, or for the rest of a name when it comes last. The pattern with
/// the most levels wins, then the one that comes first.
type Rule = (&'static str, bool, Level, Text, Text);

const STORAGE: Text = (
    "Ayarlar > Sistem > Depolama > Geçici dosyalar bölümünden sil. DiskGrove bunu kendisi silmez.",
    "Delete it in Settings > System > Storage > Temporary files. DiskGrove does not delete this itself.",
);

#[rustfmt::skip]
const RULES: &[Rule] = &[
    // Windows itself
    ("windows", true, Keep, ("Windows", "Windows"), ("İşletim sisteminin dosyaları. Silersen Windows açılmayabilir.", "Files of the operating system. Windows may not start if you delete them.")),
    ("windows/system32", true, Keep, ("Windows sistem dosyaları", "Windows system files"), ("Windows'un çekirdeği, sürücüler ve sistem programları. Silersen bilgisayar açılmaz.", "The core of Windows, drivers and system programs. The computer will not start without them.")),
    ("windows/syswow64", true, Keep, ("Windows sistem dosyaları", "Windows system files"), ("32 bit programların çalışması için gereken sistem dosyaları.", "System files that 32-bit programs need to run.")),
    ("windows/winsxs", true, Keep, ("Windows bileşen deposu", "Windows component store"), ("Güncelleme ve onarım için gereken bileşenler. Göründüğünden az yer kaplar, çünkü dosyaların çoğu System32 ile ortaktır. Elle silinmez.", "Components needed for updates and repairs. It takes less space than it seems, because most of its files are shared with System32. Do not delete it by hand.")),
    ("windows/installer", true, Keep, ("Kurulum kayıtları", "Installer records"), ("Programları kaldırmak ve güncellemek için gerekir. Silersen bazı programları kaldıramazsın.", "Needed to uninstall and update programs. Without it you cannot uninstall some of them.")),
    ("boot", true, Keep, ("Açılış dosyaları", "Boot files"), ("Windows'un açılması için gerekir.", "Windows needs it to start.")),
    ("efi", true, Keep, ("Açılış dosyaları", "Boot files"), ("Windows'un açılması için gerekir.", "Windows needs it to start.")),
    ("bootmgr", false, Keep, ("Açılış dosyası", "Boot file"), ("Windows'un açılması için gerekir.", "Windows needs it to start.")),
    ("recovery", true, Keep, ("Kurtarma dosyaları", "Recovery files"), ("Windows bozulursa onarmak için gerekir.", "Needed to repair Windows if it breaks.")),
    ("system volume information", true, Keep, ("Geri yükleme noktaları", "Restore points"), ("Sistem geri yükleme kayıtları. Yer açmak için Sistem Koruması ayarından sınırını düşür.", "System Restore data. To free space, lower its limit in System Protection.")),
    ("pagefile.sys", false, Keep, ("Sanal bellek", "Virtual memory"), ("Windows bellek yetmediğinde bunu kullanır. Boyutunu Windows yönetir.", "Windows uses it when memory runs out, and manages its size.")),
    ("swapfile.sys", false, Keep, ("Sanal bellek", "Virtual memory"), ("Windows uygulamaları için bellek dosyası. Windows yönetir.", "Memory file for Windows apps. Managed by Windows.")),
    ("hiberfil.sys", false, Keep, ("Hazırda bekletme dosyası", "Hibernation file"), ("Elle silinmez. Hazırda bekletmeyi ve hızlı başlatmayı kullanmıyorsan, yönetici komut satırında `powercfg /h off` yazınca kendiliğinden gider.", "Do not delete it by hand. If you use neither hibernation nor fast startup, run `powercfg /h off` in an administrator command prompt and it goes away by itself.")),
    ("program files*", false, Keep, ("Kurulu programlar", "Installed programs"), ("Programların bulunduğu ana klasör. Program kaldırmak için Ayarlar > Uygulamalar'ı kullan.", "The main folder of your programs. To uninstall one, use Settings > Apps.")),
    ("program files*/windows*", true, Keep, ("Windows bileşeni", "Windows component"), ("Windows ile gelen uygulama ve bileşenler.", "Apps and components that come with Windows.")),
    ("program files*/internet explorer", true, Keep, ("Windows bileşeni", "Windows component"), ("Windows ile gelir, bazı programlar hâlâ kullanır.", "Comes with Windows, and some programs still use it.")),
    ("program files*/common files", true, Keep, ("Ortak program dosyaları", "Shared program files"), ("Birden çok programın birlikte kullandığı dosyalar. Silersen başka programlar bozulabilir.", "Files that several programs share. Deleting them can break other programs.")),
    ("programdata", false, Keep, ("Ortak program verileri", "Shared program data"), ("Programların tüm kullanıcılar için tuttuğu ayar ve veriler.", "Settings and data that programs keep for all users.")),
    ("programdata/microsoft", true, Keep, ("Windows verileri", "Windows data"), ("Windows ve Microsoft programlarının ayarları, Defender kayıtları.", "Settings of Windows and Microsoft programs, and Defender records.")),
    ("programdata/package cache", true, Keep, ("Kurulum kayıtları", "Installer records"), ("Programları onarmak ve kaldırmak için gerekir.", "Needed to repair and uninstall programs.")),

    // The user's own things
    ("users", false, Keep, ("Kullanıcılar", "Users"), ("Bu bilgisayardaki herkesin kişisel dosyaları.", "The personal files of everyone on this computer.")),
    ("users/*", false, Keep, ("Kullanıcı klasörü", "User folder"), ("Masaüstü, belgeler, resimler ve program ayarları burada. Tek tek içindekilere bak.", "Holds the desktop, documents, pictures and program settings. Look at the items inside one by one.")),
    ("users/*/desktop", false, Keep, ("Masaüstü", "Desktop"), ("Kendi dosyaların. Klasörün kendisini değil, istemediğin dosyaları tek tek sil.", "Your own files. Delete the ones you do not want, not the folder itself.")),
    ("users/*/documents", false, Keep, ("Belgeler", "Documents"), ("Kendi dosyaların; oyun kayıtları da burada olabilir. İstemediklerini tek tek sil.", "Your own files; saved games may be here too. Delete the ones you do not want one by one.")),
    ("users/*/pictures", false, Keep, ("Resimler", "Pictures"), ("Kendi dosyaların. İstemediklerini tek tek sil.", "Your own files. Delete the ones you do not want one by one.")),
    ("users/*/videos", false, Keep, ("Videolar", "Videos"), ("Kendi dosyaların. İstemediklerini tek tek sil.", "Your own files. Delete the ones you do not want one by one.")),
    ("users/*/music", false, Keep, ("Müzik", "Music"), ("Kendi dosyaların. İstemediklerini tek tek sil.", "Your own files. Delete the ones you do not want one by one.")),
    ("users/*/downloads", false, Keep, ("İndirilenler", "Downloads"), ("İndirdiğin dosyalar. Klasörün kendisini silme; içindeki eski kurulum ve zip dosyaları genelde silinebilir.", "Files you downloaded. Do not delete the folder itself; old installers and zip files in it can usually go.")),
    ("users/*/onedrive*", true, Keep, ("OneDrive", "OneDrive"), ("Buluta eşitlenir: buradan sildiğin dosya buluttan ve öteki cihazlarından da silinir. Yalnızca yer açmak için dosyaya sağ tıklayıp \"Alan boşalt\"ı seç.", "Synced with the cloud: a file you delete here is also deleted from the cloud and your other devices. Just to free space, right-click the file and choose \"Free up space\".")),
    ("users/*/ntuser*", false, Keep, ("Kullanıcı ayarları", "User settings"), ("Windows hesabının ayar kaydı. Silersen oturumun bozulur.", "The settings of your Windows account. Deleting it breaks your sign-in.")),
    ("users/*/appdata", false, Keep, ("Program ayarları", "Program settings"), ("Programlarının ayar ve verileri. Tamamı silinmez, içinde temizlenebilecek yerler olabilir.", "Settings and data of your programs. Do not delete all of it; some places inside may be cleaned.")),
    ("users/*/appdata/local", false, Keep, ("Program verileri", "Program data"), ("Programların bu bilgisayardaki verileri. Tamamı silinmez.", "Program data on this computer. Do not delete all of it.")),
    ("users/*/appdata/locallow", false, Keep, ("Program verileri", "Program data"), ("Programların, çoğunlukla da oyunların verileri. Tamamı silinmez.", "Data of programs, mostly games. Do not delete all of it.")),
    ("users/*/appdata/roaming", false, Keep, ("Program ayarları", "Program settings"), ("Programların ayarları. Tamamı silinmez.", "Settings of your programs. Do not delete all of it.")),
    ("users/*/appdata/local/microsoft", true, Keep, ("Windows verileri", "Windows data"), ("Windows ve Microsoft programlarının verileri.", "Data of Windows and Microsoft programs.")),
    ("users/*/appdata/roaming/microsoft", true, Keep, ("Windows ayarları", "Windows settings"), ("Başlat menüsü, Office şablonları ve kayıtlı kimlik bilgileri burada.", "Holds the Start menu, Office templates and saved credentials.")),
    ("users/*/appdata/local/packages", true, Keep, ("Mağaza uygulamalarının verileri", "Store app data"), ("Yer açmak için uygulamayı Ayarlar > Uygulamalar'dan sıfırla ya da kaldır.", "To free space, reset or uninstall the app in Settings > Apps.")),
    ("users/*/appdata/local/google/chrome/user data", true, Keep, ("Chrome profili", "Chrome profile"), ("Yer imlerin, şifrelerin ve oturumların burada.", "Holds your bookmarks, passwords and sign-ins.")),
    ("users/*/appdata/local/microsoft/edge/user data", true, Keep, ("Edge profili", "Edge profile"), ("Yer imlerin, şifrelerin ve oturumların burada.", "Holds your bookmarks, passwords and sign-ins.")),
    ("users/*/appdata/local/bravesoftware/brave-browser/user data", true, Keep, ("Brave profili", "Brave profile"), ("Yer imlerin, şifrelerin ve oturumların burada.", "Holds your bookmarks, passwords and sign-ins.")),
    ("users/*/appdata/roaming/mozilla/firefox/profiles", true, Keep, ("Firefox profili", "Firefox profile"), ("Yer imlerin, şifrelerin ve oturumların burada.", "Holds your bookmarks, passwords and sign-ins.")),

    // Safe to clean
    ("$recycle.bin", true, Clean, ("Geri Dönüşüm Kutusu", "Recycle Bin"), ("Sildiğin dosyalar burada bekliyor. Masaüstündeki kutuya sağ tıklayıp boşalt.", "Files you deleted wait here. Right-click the bin on the desktop to empty it.")),
    ("windows.old", true, Clean, ("Eski Windows sürümü", "Previous Windows version"), ("Büyük güncellemeden önceki Windows. Silersen eski sürüme dönemezsin. Ayarlar > Sistem > Depolama > Geçici dosyalar bölümünden sil.", "Windows as it was before a big update. Without it you cannot go back to the old version. Delete it in Settings > System > Storage > Temporary files.")),
    ("$windows.~*", true, Clean, ("Windows kurulum artıkları", "Windows setup leftovers"), STORAGE),
    ("windows/temp", true, Clean, ("Windows geçici dosyaları", "Windows temporary files"), STORAGE),
    ("windows/softwaredistribution/download", true, Clean, ("İndirilmiş güncellemeler", "Downloaded updates"), STORAGE),
    ("windows/softwaredistribution/deliveryoptimization", true, Clean, ("Güncelleme paylaşım önbelleği", "Update sharing cache"), STORAGE),
    ("windows/memory.dmp", false, Clean, ("Çökme kaydı", "Crash dump"), STORAGE),
    ("windows/minidump", true, Clean, ("Çökme kayıtları", "Crash dumps"), STORAGE),
    ("windows/livekernelreports", true, Clean, ("Çökme kayıtları", "Crash dumps"), STORAGE),
    ("programdata/microsoft/windows/wer", true, Clean, ("Hata raporları", "Error reports"), STORAGE),
    ("users/*/appdata/local/temp", true, Clean, ("Geçici dosyalar", "Temporary files"), ("Programların işi bitince bıraktığı dosyalar. Önce açık programları kapat; klasörün kendisini değil, içindekileri sil. Kullanımda olanlar silinmez.", "Files that programs left behind. Close your programs first, then delete what is inside, not the folder itself. Files in use stay.")),
    ("users/*/appdata/local/crashdumps", true, Clean, ("Çökme kayıtları", "Crash dumps"), ("Kapanan programların hata kayıtları. Sorun incelemiyorsan gerekmez.", "Records of programs that crashed. Not needed unless you are looking into a problem.")),
    ("users/*/appdata/local/microsoft/windows/wer", true, Clean, ("Hata raporları", "Error reports"), ("Windows hata raporları. Silinebilir.", "Windows error reports. They can be deleted.")),
    ("users/*/appdata/local/microsoft/windows/inetcache", true, Clean, ("İnternet önbelleği", "Internet cache"), ("Gerekirse yeniden indirilir.", "Downloaded again when needed.")),
    ("users/*/appdata/local/google/chrome/user data/*/cache", true, Clean, ("Chrome önbelleği", "Chrome cache"), ("Önce Chrome'u kapat. Siteler ilk açılışta biraz yavaş gelir; şifrelerin ve yer imlerin silinmez.", "Close Chrome first. Sites load a little slower the first time; your passwords and bookmarks stay.")),
    ("users/*/appdata/local/google/chrome/user data/*/code cache", true, Clean, ("Chrome önbelleği", "Chrome cache"), ("Önce Chrome'u kapat. Yeniden oluşur.", "Close Chrome first. It is created again.")),
    ("users/*/appdata/local/microsoft/edge/user data/*/cache", true, Clean, ("Edge önbelleği", "Edge cache"), ("Önce Edge'i kapat. Şifrelerin ve yer imlerin silinmez.", "Close Edge first. Your passwords and bookmarks stay.")),
    ("users/*/appdata/local/microsoft/edge/user data/*/code cache", true, Clean, ("Edge önbelleği", "Edge cache"), ("Önce Edge'i kapat. Yeniden oluşur.", "Close Edge first. It is created again.")),
    ("users/*/appdata/local/bravesoftware/brave-browser/user data/*/cache", true, Clean, ("Brave önbelleği", "Brave cache"), ("Önce Brave'i kapat. Şifrelerin ve yer imlerin silinmez.", "Close Brave first. Your passwords and bookmarks stay.")),
    ("users/*/appdata/local/mozilla/firefox/profiles/*/cache2", true, Clean, ("Firefox önbelleği", "Firefox cache"), ("Önce Firefox'u kapat. Şifrelerin ve yer imlerin silinmez.", "Close Firefox first. Your passwords and bookmarks stay.")),
    ("users/*/appdata/local/spotify/data", true, Clean, ("Spotify önbelleği", "Spotify cache"), ("Önce Spotify'ı kapat. Dinledikçe yeniden dolar.", "Close Spotify first. It fills up again as you listen.")),
    ("users/*/appdata/local/spotify/storage", true, Clean, ("Spotify önbelleği", "Spotify cache"), ("Önce Spotify'ı kapat. Çevrimdışı dinlemek için indirdiğin şarkılar da silinebilir, yeniden indirmen gerekir.", "Close Spotify first. Songs you downloaded for offline listening may go too, and you would have to download them again.")),
    ("users/*/appdata/local/packages/spotifyab.spotifymusic*/localcache/spotify/data", true, Clean, ("Spotify önbelleği", "Spotify cache"), ("Önce Spotify'ı kapat. Dinledikçe yeniden dolar.", "Close Spotify first. It fills up again as you listen.")),
    ("users/*/appdata/roaming/discord/cache", true, Clean, ("Discord önbelleği", "Discord cache"), ("Önce Discord'u kapat. Yeniden oluşur.", "Close Discord first. It is created again.")),
    ("users/*/appdata/roaming/discord/code cache", true, Clean, ("Discord önbelleği", "Discord cache"), ("Önce Discord'u kapat. Yeniden oluşur.", "Close Discord first. It is created again.")),
    ("users/*/appdata/roaming/code/cache", true, Clean, ("VS Code önbelleği", "VS Code cache"), ("Önce VS Code'u kapat. Yeniden oluşur.", "Close VS Code first. It is created again.")),
    ("users/*/appdata/roaming/code/cacheddata", true, Clean, ("VS Code önbelleği", "VS Code cache"), ("Önce VS Code'u kapat. Yeniden oluşur.", "Close VS Code first. It is created again.")),
    ("users/*/appdata/roaming/code/cachedextensionvsixs", true, Clean, ("VS Code eklenti paketleri", "VS Code extension packages"), ("Kurulmuş eklentilerin indirme paketleri. Silinebilir.", "Download packages of installed extensions. They can be deleted.")),
    ("users/*/appdata/local/nvidia/dxcache", true, Clean, ("NVIDIA gölgelendirici önbelleği", "NVIDIA shader cache"), ("Yeniden oluşur; oyunlar ilk açılışta biraz takılabilir.", "It is created again; games may stutter a little the first time.")),
    ("users/*/appdata/local/nvidia/glcache", true, Clean, ("NVIDIA gölgelendirici önbelleği", "NVIDIA shader cache"), ("Yeniden oluşur; oyunlar ilk açılışta biraz takılabilir.", "It is created again; games may stutter a little the first time.")),
    ("users/*/appdata/local/amd/dxcache", true, Clean, ("AMD gölgelendirici önbelleği", "AMD shader cache"), ("Yeniden oluşur; oyunlar ilk açılışta biraz takılabilir.", "It is created again; games may stutter a little the first time.")),
    ("users/*/appdata/local/d3dscache", true, Clean, ("DirectX önbelleği", "DirectX cache"), ("Yeniden oluşur; oyunlar ilk açılışta biraz takılabilir.", "It is created again; games may stutter a little the first time.")),
    ("users/*/appdata/local/epicgameslauncher/saved/webcache*", true, Clean, ("Epic Games önbelleği", "Epic Games cache"), ("Önce Epic Games Launcher'ı kapat. Yeniden oluşur.", "Close the Epic Games Launcher first. It is created again.")),
    ("users/*/appdata/local/unrealengine/common/deriveddatacache", true, Clean, ("Unreal Engine önbelleği", "Unreal Engine cache"), ("Projelerin silinmez, ama açılırken gölgelendiriciler yeniden derlenir; bu uzun sürebilir.", "Your projects stay, but shaders are compiled again when you open them, which can take long.")),
    ("users/*/appdata/local/npm-cache", true, Clean, ("npm önbelleği", "npm cache"), ("Paketler gerektiğinde yeniden indirilir.", "Packages are downloaded again when needed.")),
    ("users/*/appdata/local/pip/cache", true, Clean, ("pip önbelleği", "pip cache"), ("Paketler gerektiğinde yeniden indirilir.", "Packages are downloaded again when needed.")),
    ("users/*/.gradle/caches", true, Clean, ("Gradle önbelleği", "Gradle cache"), ("Paketler gerektiğinde yeniden indirilir.", "Packages are downloaded again when needed.")),
    ("program files*/steam/steamapps/shadercache", true, Clean, ("Steam gölgelendirici önbelleği", "Steam shader cache"), ("Önce Steam'i kapat. Yeniden oluşur.", "Close Steam first. It is created again.")),
    ("steamlibrary/steamapps/shadercache", true, Clean, ("Steam gölgelendirici önbelleği", "Steam shader cache"), ("Önce Steam'i kapat. Yeniden oluşur.", "Close Steam first. It is created again.")),

    // Games and engines live one level deeper than their launcher
    ("program files*/epic games/ue_*", true, Known, ("Unreal Engine (Epic Games)", "Unreal Engine (Epic Games)"), ("Oyun geliştirme motoru. Kaldırmak için Epic Games Launcher > Unreal Engine > Kitaplık'ı kullan.", "Game engine. To uninstall it, use Epic Games Launcher > Unreal Engine > Library.")),
    ("program files*/epic games/*", true, Known, ("Epic Games oyunu", "Epic Games game"), ("Epic Games Launcher ile kurulmuş. Oradan kaldır.", "Installed with the Epic Games Launcher. Uninstall it there.")),
    ("program files*/steam/steamapps/common/*", true, Known, ("Steam oyunu", "Steam game"), ("Steam ile kurulmuş. Steam > Kütüphane'den kaldır.", "Installed with Steam. Uninstall it in Steam > Library.")),
    ("steamlibrary/steamapps/common/*", true, Known, ("Steam oyunu", "Steam game"), ("Steam ile kurulmuş. Steam > Kütüphane'den kaldır.", "Installed with Steam. Uninstall it in Steam > Library.")),
];

/// Where programs keep their folders. The bool tells program files from data.
const HOMES: &[(&str, bool)] = &[
    ("program files*", true),
    ("users/*/appdata/local/programs", true),
    ("programdata", false),
    ("users/*/appdata/local", false),
    ("users/*/appdata/locallow", false),
    ("users/*/appdata/roaming", false),
];

/// Folder name (lower case, `*` at the end allowed), program or publisher, what it is.
#[rustfmt::skip]
const APPS: &[(&str, &str, Text)] = &[
    ("7-zip", "7-Zip", ("arşiv programı", "archive program")),
    ("adobe", "Adobe", ("Photoshop, Acrobat gibi programlar", "programs such as Photoshop and Acrobat")),
    ("amd", "AMD", ("ekran kartı yazılımı", "graphics card software")),
    ("android", "Google Android", ("Android geliştirme araçları", "Android development tools")),
    ("anthropic*", "Anthropic", ("Claude uygulaması", "the Claude app")),
    ("apple*", "Apple", ("iTunes, iCloud ve cihaz yedekleri", "iTunes, iCloud and device backups")),
    ("asus*", "ASUS", ("donanım yazılımı", "hardware software")),
    ("autodesk", "Autodesk", ("tasarım programları", "design programs")),
    ("battle.net", "Blizzard", ("oyun başlatıcısı", "game launcher")),
    ("blender foundation", "Blender", ("3B tasarım programı", "3D design program")),
    ("bravesoftware", "Brave", ("internet tarayıcısı", "web browser")),
    ("canon*", "Canon", ("yazıcı ve tarayıcı yazılımı", "printer and scanner software")),
    ("canva", "Canva", ("tasarım programı", "design program")),
    ("claude*", "Anthropic", ("Claude uygulaması", "the Claude app")),
    ("code", "Microsoft VS Code", ("kod düzenleyici", "code editor")),
    ("cursor", "Cursor", ("kod düzenleyici", "code editor")),
    ("dell", "Dell", ("donanım yazılımı", "hardware software")),
    ("discord", "Discord", ("sohbet programı", "chat program")),
    ("diskgrove", "DiskGrove", ("bu programın ayarları", "settings of this program")),
    ("docker*", "Docker", ("yazılım geliştirme aracı", "software development tool")),
    ("dotnet", "Microsoft .NET", ("birçok programın çalışması için gerekir", "many programs need it to run")),
    ("dropbox", "Dropbox", ("bulut depolama", "cloud storage")),
    ("ea games", "Electronic Arts", ("oyunlar", "games")),
    ("electronic arts", "Electronic Arts", ("oyunlar", "games")),
    ("epic", "Epic Games", ("oyun başlatıcısı", "game launcher")),
    ("epic games", "Epic Games", ("oyunlar ve Unreal Engine", "games and Unreal Engine")),
    ("epicgameslauncher", "Epic Games", ("oyun başlatıcısı", "game launcher")),
    ("figma", "Figma", ("tasarım programı", "design program")),
    ("git", "Git", ("sürüm denetim aracı", "version control tool")),
    ("github*", "GitHub", ("yazılım geliştirme aracı", "software development tool")),
    ("google", "Google", ("Chrome, Drive gibi programlar", "programs such as Chrome and Drive")),
    ("hp", "HP", ("donanım yazılımı", "hardware software")),
    ("intel", "Intel", ("donanım sürücüleri", "hardware drivers")),
    ("java", "Oracle Java", ("Java programlarının çalışması için gerekir", "Java programs need it to run")),
    ("jetbrains", "JetBrains", ("yazılım geliştirme araçları", "software development tools")),
    ("lenovo", "Lenovo", ("donanım yazılımı", "hardware software")),
    ("libreoffice", "LibreOffice", ("ofis programları", "office programs")),
    ("logitech", "Logitech", ("fare ve klavye yazılımı", "mouse and keyboard software")),
    ("microsoft*", "Microsoft", ("Office, Edge, Visual Studio gibi programlar", "programs such as Office, Edge and Visual Studio")),
    (".minecraft", "Minecraft", ("oyun; kaydettiğin dünyalar da burada", "game; your saved worlds are here too")),
    ("mojang*", "Mojang", ("Minecraft", "Minecraft")),
    ("mozilla*", "Mozilla", ("Firefox tarayıcısı", "the Firefox browser")),
    ("nodejs", "Node.js", ("yazılım geliştirme aracı", "software development tool")),
    ("notion*", "Notion", ("not programı", "notes program")),
    ("npm", "npm", ("yazılım geliştirme paketleri", "software development packages")),
    ("nvidia*", "NVIDIA", ("ekran kartı yazılımı", "graphics card software")),
    ("obs-studio", "OBS Studio", ("ekran kaydı programı", "screen recording program")),
    ("obsidian", "Obsidian", ("not programı", "notes program")),
    ("opera*", "Opera", ("internet tarayıcısı", "web browser")),
    ("oracle", "Oracle", ("VirtualBox, Java gibi programlar", "programs such as VirtualBox and Java")),
    ("python*", "Python", ("yazılım geliştirme aracı", "software development tool")),
    ("realtek", "Realtek", ("ses ve ağ sürücüleri", "sound and network drivers")),
    ("riot games", "Riot Games", ("League of Legends, Valorant", "League of Legends, Valorant")),
    ("roblox", "Roblox", ("oyun", "game")),
    ("rockstar games", "Rockstar Games", ("GTA gibi oyunlar", "games such as GTA")),
    ("samsung*", "Samsung", ("telefon ve donanım yazılımı", "phone and hardware software")),
    ("slack", "Slack", ("sohbet programı", "chat program")),
    ("spotify", "Spotify", ("müzik programı", "music program")),
    ("steam", "Valve Steam", ("oyun başlatıcısı ve oyunlar", "game launcher and games")),
    ("teamviewer", "TeamViewer", ("uzaktan bağlantı programı", "remote access program")),
    ("telegram desktop", "Telegram", ("sohbet programı", "chat program")),
    ("ubisoft*", "Ubisoft", ("oyunlar", "games")),
    ("unity*", "Unity", ("oyun geliştirme motoru", "game engine")),
    ("unrealengine", "Epic Games", ("Unreal Engine verileri", "Unreal Engine data")),
    ("videolan", "VLC", ("video oynatıcı", "video player")),
    ("whatsapp", "WhatsApp", ("sohbet programı", "chat program")),
    ("winrar", "WinRAR", ("arşiv programı", "archive program")),
    ("zoom*", "Zoom", ("görüntülü görüşme programı", "video call program")),
];

/// Lower-case names below the drive letter; `None` for other kinds of paths.
fn parts(path: &Path) -> Option<Vec<String>> {
    let text = path.to_string_lossy().replace('/', "\\");
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let mut parts = text.split('\\').filter(|p| !p.is_empty());
    parts.next().filter(|p| p.ends_with(':'))?;
    Some(parts.map(str::to_lowercase).collect())
}

fn matches(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(start) => name.starts_with(start),
        None => pattern == name,
    }
}

/// Number of levels in the pattern when `path` lies at or below it.
fn covers(pattern: &str, path: &[String]) -> Option<usize> {
    let mut depth = 0;
    for p in pattern.split('/') {
        if !matches(p, path.get(depth)?) {
            return None;
        }
        depth += 1;
    }
    Some(depth)
}

pub fn advise(path: &Path) -> Option<Advice> {
    let path = parts(path)?;
    let mut best: Option<(usize, &Rule)> = None;
    for rule in RULES {
        if let Some(depth) = covers(rule.0, &path)
            && (rule.1 || depth == path.len())
            && best.is_none_or(|(d, _)| depth > d)
        {
            best = Some((depth, rule));
        }
    }
    let app = HOMES.iter().find_map(|&(home, program)| {
        let depth = covers(home, &path)?;
        let name = path.get(depth)?;
        // AppData\Local\Programs is a home of its own.
        (home != "users/*/appdata/local" || name != "programs").then_some((depth + 1, name, program))
    });
    // A rule about the program's own folder, or something in it, is more exact.
    if let Some((depth, name, program)) = app
        && best.is_none_or(|(d, _)| d < depth)
    {
        return Some(app_advice(name, program));
    }
    best.map(|(_, r)| Advice { level: r.2, name: pick(r.3).into(), text: pick(r.4).into() })
}

fn app_advice(name: &str, program: bool) -> Advice {
    let how = if program {
        t("Klasörü silme; Ayarlar > Uygulamalar'dan kaldır.", "Do not delete the folder; uninstall it in Settings > Apps.")
    } else {
        t(
            "Programın ayar ve verileri. Programı kullanıyorsan silme; kaldırdıysan bu klasör artık kalmış olabilir.",
            "Settings and data of the program. Do not delete it if you use the program; if you uninstalled it, this folder may be a leftover.",
        )
    };
    match APPS.iter().find(|a| matches(a.0, name)) {
        Some(&(_, title, what)) => Advice {
            level: Known,
            name: title.into(),
            text: tf!("Bilinen yazılım: {}. {how}", "Known software: {}. {how}", pick(what)),
        },
        None => Advice {
            level: Unknown,
            name: t("Tanınmayan program", "Unrecognized program").into(),
            text: tf!(
                "\"{name}\" DiskGrove'un listesinde yok. Bu kötü olduğu anlamına gelmez; silmeden önce adını internette ara. {how}",
                "\"{name}\" is not on DiskGrove's list. That does not make it bad; search for its name on the internet before you delete it. {how}",
            ),
        },
    }
}

/// Places in the scanned tree that may be cleaned, largest first.
pub fn cleanable(root: &Node) -> Vec<(u64, NodePath)> {
    let Some(base) = parts(&root.disk_path(&[])) else { return Vec::new() };
    let mut out = Vec::new();
    for rule in RULES.iter().filter(|r| r.2 == Clean) {
        let pattern: Vec<&str> = rule.0.split('/').collect();
        if base.len() < pattern.len() && base.iter().zip(&pattern).all(|(b, p)| matches(p, b)) {
            find(root, &pattern[base.len()..], &mut Vec::new(), &mut out);
        }
    }
    out.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    out.dedup();
    out
}

fn find(node: &Node, pattern: &[&str], path: &mut NodePath, out: &mut Vec<(u64, NodePath)>) {
    let Some((first, rest)) = pattern.split_first() else {
        if node.size > 0 {
            out.push((node.size, path.clone()));
        }
        return;
    };
    for (i, child) in node.children.iter().enumerate() {
        if matches(first, &child.label().to_lowercase()) {
            path.push(i);
            find(child, rest, path, out);
            path.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(p: &str) -> Option<Level> {
        advise(Path::new(p)).map(|a| a.level)
    }

    #[test]
    fn levels() {
        for (path, want) in [
            (r"C:\", None),
            (r"C:\Windows\System32\drivers\x.sys", Some(Keep)),
            (r"C:\Windows\Temp\a.tmp", Some(Clean)),
            (r"C:\Users\Ali", Some(Keep)),
            (r"C:\Users\Ali\Documents", Some(Keep)),
            (r"C:\Users\Ali\Documents\ödev.docx", None),
            (r"C:\Users\Ali\AppData\Local", Some(Keep)),
            (r"C:\Users\Ali\AppData\Local\Temp", Some(Clean)),
            (r"C:\Users\Ali\AppData\Local\Temp\x\y", Some(Clean)),
            (r"C:\Users\Ali\AppData\Local\Spotify", Some(Known)),
            (r"C:\Users\Ali\AppData\Local\Spotify\Data\a", Some(Clean)),
            (r"C:\Users\Ali\AppData\Local\Google\Chrome\User Data\Default\Login Data", Some(Keep)),
            (r"C:\Users\Ali\AppData\Local\Google\Chrome\User Data\Default\Cache", Some(Clean)),
            (r"C:\Users\Ali\AppData\Local\Microsoft\Windows\Explorer", Some(Keep)),
            (r"C:\Users\Ali\AppData\Local\Programs", None),
            (r"C:\Users\Ali\AppData\Local\Programs\cursor", Some(Known)),
            (r"C:\Users\Ali\AppData\Roaming\Bilinmez", Some(Unknown)),
            (r"C:\Program Files\Epic Games\UE_5.4\Engine", Some(Known)),
            (r"C:\Program Files (x86)\Steam\steamapps\common\Oyun", Some(Known)),
            (r"C:\Program Files\WindowsApps\x", Some(Keep)),
            (r"C:\Program Files\Internet Explorer", Some(Keep)),
            (r"C:\Program Files\Garip Program", Some(Unknown)),
            (r"D:\Filmler\a.mkv", None),
            (r"\\sunucu\Windows\System32", None),
            ("/home/ali/Windows", None),
        ] {
            assert_eq!(level(path), want, "{path}");
        }
        assert!(advise(Path::new(r"C:\Program Files\Epic Games\UE_5.4")).unwrap().name.contains("Unreal"));
    }

    #[test]
    fn everything_is_translated() {
        let texts = RULES.iter().flat_map(|r| [r.3, r.4]).chain(APPS.iter().map(|a| a.2));
        for (turkish, english) in texts {
            assert!(!turkish.is_empty() && !english.is_empty());
            assert!(english.is_ascii(), "{english}");
        }
    }

    #[test]
    fn patterns_are_lower_case() {
        let all = RULES.iter().map(|r| r.0).chain(HOMES.iter().map(|h| h.0)).chain(APPS.iter().map(|a| a.0));
        for p in all {
            assert_eq!(p, p.to_lowercase());
            assert!(p.split('/').all(|s| !s.is_empty() && !s[..s.len() - 1].contains('*')), "{p}");
        }
    }

    #[test]
    fn finds_cleanable_places() {
        let dir = |name: &str, size, children| Node {
            name: std::ffi::OsString::from(name).into_boxed_os_str(),
            size, files: 1, is_dir: true, denied: false, open: false, children,
        };
        let users = |name| dir(name, 30, vec![dir("Ali", 30, vec![dir("AppData", 30, vec![dir("Local", 30, vec![
            dir("Temp", 20, vec![]), dir("CrashDumps", 0, vec![]), dir("Other", 10, vec![]),
        ])])])]);
        let drive = dir(r"C:\", 80, vec![dir("Windows", 50, vec![dir("Temp", 50, vec![])]), users("Users")]);
        assert_eq!(cleanable(&drive), [(50, vec![0, 0]), (20, vec![1, 0, 0, 0, 0])]);
        // Scanning only a part of the drive finds the same place.
        assert_eq!(cleanable(&users(r"C:\Users")), [(20, vec![0, 0, 0, 0])]);
    }
}
