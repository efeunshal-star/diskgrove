//! What a file or folder is, and whether it is wise to delete it.
//!
//! Rules only speak about places they know. No rule means no mark, which is
//! not a promise that something is safe to delete.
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
type Rule = (&'static str, bool, Level, &'static str, &'static str);

const STORAGE: &str = "Ayarlar > Sistem > Depolama > Geçici dosyalar bölümünden sil. DiskGrove bunu kendisi silmez.";

#[rustfmt::skip]
const RULES: &[Rule] = &[
    // Windows itself
    ("windows", true, Keep, "Windows", "İşletim sisteminin dosyaları. Silersen Windows açılmayabilir."),
    ("windows/system32", true, Keep, "Windows sistem dosyaları", "Windows'un çekirdeği, sürücüler ve sistem programları. Silersen bilgisayar açılmaz."),
    ("windows/syswow64", true, Keep, "Windows sistem dosyaları", "32 bit programların çalışması için gereken sistem dosyaları."),
    ("windows/winsxs", true, Keep, "Windows bileşen deposu", "Güncelleme ve onarım için gereken bileşenler. Göründüğünden az yer kaplar, çünkü dosyaların çoğu System32 ile ortaktır. Elle silinmez."),
    ("windows/installer", true, Keep, "Kurulum kayıtları", "Programları kaldırmak ve güncellemek için gerekir. Silersen bazı programları kaldıramazsın."),
    ("boot", true, Keep, "Açılış dosyaları", "Windows'un açılması için gerekir."),
    ("efi", true, Keep, "Açılış dosyaları", "Windows'un açılması için gerekir."),
    ("bootmgr", false, Keep, "Açılış dosyası", "Windows'un açılması için gerekir."),
    ("recovery", true, Keep, "Kurtarma dosyaları", "Windows bozulursa onarmak için gerekir."),
    ("system volume information", true, Keep, "Geri yükleme noktaları", "Sistem geri yükleme kayıtları. Yer açmak için Sistem Koruması ayarından sınırını düşür."),
    ("pagefile.sys", false, Keep, "Sanal bellek", "Windows bellek yetmediğinde bunu kullanır. Boyutunu Windows yönetir."),
    ("swapfile.sys", false, Keep, "Sanal bellek", "Windows uygulamaları için bellek dosyası. Windows yönetir."),
    ("hiberfil.sys", false, Keep, "Hazırda bekletme dosyası", "Elle silinmez. Hazırda bekletmeyi ve hızlı başlatmayı kullanmıyorsan, yönetici komut satırında `powercfg /h off` yazınca kendiliğinden gider."),
    ("program files*", false, Keep, "Kurulu programlar", "Programların bulunduğu ana klasör. Program kaldırmak için Ayarlar > Uygulamalar'ı kullan."),
    ("program files*/windows*", true, Keep, "Windows bileşeni", "Windows ile gelen uygulama ve bileşenler."),
    ("program files*/internet explorer", true, Keep, "Windows bileşeni", "Windows ile gelir, bazı programlar hâlâ kullanır."),
    ("program files*/common files", true, Keep, "Ortak program dosyaları", "Birden çok programın birlikte kullandığı dosyalar. Silersen başka programlar bozulabilir."),
    ("programdata", false, Keep, "Ortak program verileri", "Programların tüm kullanıcılar için tuttuğu ayar ve veriler."),
    ("programdata/microsoft", true, Keep, "Windows verileri", "Windows ve Microsoft programlarının ayarları, Defender kayıtları."),
    ("programdata/package cache", true, Keep, "Kurulum kayıtları", "Programları onarmak ve kaldırmak için gerekir."),

    // The user's own things
    ("users", false, Keep, "Kullanıcılar", "Bu bilgisayardaki herkesin kişisel dosyaları."),
    ("users/*", false, Keep, "Kullanıcı klasörü", "Masaüstü, belgeler, resimler ve program ayarları burada. Tek tek içindekilere bak."),
    ("users/*/desktop", false, Keep, "Masaüstü", "Kendi dosyaların. Klasörün kendisini değil, istemediğin dosyaları tek tek sil."),
    ("users/*/documents", false, Keep, "Belgeler", "Kendi dosyaların; oyun kayıtları da burada olabilir. İstemediklerini tek tek sil."),
    ("users/*/pictures", false, Keep, "Resimler", "Kendi dosyaların. İstemediklerini tek tek sil."),
    ("users/*/videos", false, Keep, "Videolar", "Kendi dosyaların. İstemediklerini tek tek sil."),
    ("users/*/music", false, Keep, "Müzik", "Kendi dosyaların. İstemediklerini tek tek sil."),
    ("users/*/downloads", false, Keep, "İndirilenler", "İndirdiğin dosyalar. Klasörün kendisini silme; içindeki eski kurulum ve zip dosyaları genelde silinebilir."),
    ("users/*/onedrive*", true, Keep, "OneDrive", "Buluta eşitlenir: buradan sildiğin dosya buluttan ve öteki cihazlarından da silinir. Yalnızca yer açmak için dosyaya sağ tıklayıp \"Alan boşalt\"ı seç."),
    ("users/*/ntuser*", false, Keep, "Kullanıcı ayarları", "Windows hesabının ayar kaydı. Silersen oturumun bozulur."),
    ("users/*/appdata", false, Keep, "Program ayarları", "Programlarının ayar ve verileri. Tamamı silinmez, içinde temizlenebilecek yerler olabilir."),
    ("users/*/appdata/local", false, Keep, "Program verileri", "Programların bu bilgisayardaki verileri. Tamamı silinmez."),
    ("users/*/appdata/locallow", false, Keep, "Program verileri", "Programların, çoğunlukla da oyunların verileri. Tamamı silinmez."),
    ("users/*/appdata/roaming", false, Keep, "Program ayarları", "Programların ayarları. Tamamı silinmez."),
    ("users/*/appdata/local/microsoft", true, Keep, "Windows verileri", "Windows ve Microsoft programlarının verileri."),
    ("users/*/appdata/roaming/microsoft", true, Keep, "Windows ayarları", "Başlat menüsü, Office şablonları ve kayıtlı kimlik bilgileri burada."),
    ("users/*/appdata/local/packages", true, Keep, "Mağaza uygulamalarının verileri", "Yer açmak için uygulamayı Ayarlar > Uygulamalar'dan sıfırla ya da kaldır."),
    ("users/*/appdata/local/google/chrome/user data", true, Keep, "Chrome profili", "Yer imlerin, şifrelerin ve oturumların burada."),
    ("users/*/appdata/local/microsoft/edge/user data", true, Keep, "Edge profili", "Yer imlerin, şifrelerin ve oturumların burada."),
    ("users/*/appdata/local/bravesoftware/brave-browser/user data", true, Keep, "Brave profili", "Yer imlerin, şifrelerin ve oturumların burada."),
    ("users/*/appdata/roaming/mozilla/firefox/profiles", true, Keep, "Firefox profili", "Yer imlerin, şifrelerin ve oturumların burada."),

    // Safe to clean
    ("$recycle.bin", true, Clean, "Geri Dönüşüm Kutusu", "Sildiğin dosyalar burada bekliyor. Masaüstündeki kutuya sağ tıklayıp boşalt."),
    ("windows.old", true, Clean, "Eski Windows sürümü", "Büyük güncellemeden önceki Windows. Silersen eski sürüme dönemezsin. Ayarlar > Sistem > Depolama > Geçici dosyalar bölümünden sil."),
    ("$windows.~*", true, Clean, "Windows kurulum artıkları", STORAGE),
    ("windows/temp", true, Clean, "Windows geçici dosyaları", STORAGE),
    ("windows/softwaredistribution/download", true, Clean, "İndirilmiş güncellemeler", STORAGE),
    ("windows/softwaredistribution/deliveryoptimization", true, Clean, "Güncelleme paylaşım önbelleği", STORAGE),
    ("windows/memory.dmp", false, Clean, "Çökme kaydı", STORAGE),
    ("windows/minidump", true, Clean, "Çökme kayıtları", STORAGE),
    ("windows/livekernelreports", true, Clean, "Çökme kayıtları", STORAGE),
    ("programdata/microsoft/windows/wer", true, Clean, "Hata raporları", STORAGE),
    ("users/*/appdata/local/temp", true, Clean, "Geçici dosyalar", "Programların işi bitince bıraktığı dosyalar. Önce açık programları kapat; klasörün kendisini değil, içindekileri sil. Kullanımda olanlar silinmez."),
    ("users/*/appdata/local/crashdumps", true, Clean, "Çökme kayıtları", "Kapanan programların hata kayıtları. Sorun incelemiyorsan gerekmez."),
    ("users/*/appdata/local/microsoft/windows/wer", true, Clean, "Hata raporları", "Windows hata raporları. Silinebilir."),
    ("users/*/appdata/local/microsoft/windows/inetcache", true, Clean, "İnternet önbelleği", "Gerekirse yeniden indirilir."),
    ("users/*/appdata/local/google/chrome/user data/*/cache", true, Clean, "Chrome önbelleği", "Önce Chrome'u kapat. Siteler ilk açılışta biraz yavaş gelir; şifrelerin ve yer imlerin silinmez."),
    ("users/*/appdata/local/google/chrome/user data/*/code cache", true, Clean, "Chrome önbelleği", "Önce Chrome'u kapat. Yeniden oluşur."),
    ("users/*/appdata/local/microsoft/edge/user data/*/cache", true, Clean, "Edge önbelleği", "Önce Edge'i kapat. Şifrelerin ve yer imlerin silinmez."),
    ("users/*/appdata/local/microsoft/edge/user data/*/code cache", true, Clean, "Edge önbelleği", "Önce Edge'i kapat. Yeniden oluşur."),
    ("users/*/appdata/local/bravesoftware/brave-browser/user data/*/cache", true, Clean, "Brave önbelleği", "Önce Brave'i kapat. Şifrelerin ve yer imlerin silinmez."),
    ("users/*/appdata/local/mozilla/firefox/profiles/*/cache2", true, Clean, "Firefox önbelleği", "Önce Firefox'u kapat. Şifrelerin ve yer imlerin silinmez."),
    ("users/*/appdata/local/spotify/data", true, Clean, "Spotify önbelleği", "Önce Spotify'ı kapat. Dinledikçe yeniden dolar."),
    ("users/*/appdata/local/spotify/storage", true, Clean, "Spotify önbelleği", "Önce Spotify'ı kapat. Çevrimdışı dinlemek için indirdiğin şarkılar da silinebilir, yeniden indirmen gerekir."),
    ("users/*/appdata/local/packages/spotifyab.spotifymusic*/localcache/spotify/data", true, Clean, "Spotify önbelleği", "Önce Spotify'ı kapat. Dinledikçe yeniden dolar."),
    ("users/*/appdata/roaming/discord/cache", true, Clean, "Discord önbelleği", "Önce Discord'u kapat. Yeniden oluşur."),
    ("users/*/appdata/roaming/discord/code cache", true, Clean, "Discord önbelleği", "Önce Discord'u kapat. Yeniden oluşur."),
    ("users/*/appdata/roaming/code/cache", true, Clean, "VS Code önbelleği", "Önce VS Code'u kapat. Yeniden oluşur."),
    ("users/*/appdata/roaming/code/cacheddata", true, Clean, "VS Code önbelleği", "Önce VS Code'u kapat. Yeniden oluşur."),
    ("users/*/appdata/roaming/code/cachedextensionvsixs", true, Clean, "VS Code eklenti paketleri", "Kurulmuş eklentilerin indirme paketleri. Silinebilir."),
    ("users/*/appdata/local/nvidia/dxcache", true, Clean, "NVIDIA gölgelendirici önbelleği", "Yeniden oluşur; oyunlar ilk açılışta biraz takılabilir."),
    ("users/*/appdata/local/nvidia/glcache", true, Clean, "NVIDIA gölgelendirici önbelleği", "Yeniden oluşur; oyunlar ilk açılışta biraz takılabilir."),
    ("users/*/appdata/local/amd/dxcache", true, Clean, "AMD gölgelendirici önbelleği", "Yeniden oluşur; oyunlar ilk açılışta biraz takılabilir."),
    ("users/*/appdata/local/d3dscache", true, Clean, "DirectX önbelleği", "Yeniden oluşur; oyunlar ilk açılışta biraz takılabilir."),
    ("users/*/appdata/local/epicgameslauncher/saved/webcache*", true, Clean, "Epic Games önbelleği", "Önce Epic Games Launcher'ı kapat. Yeniden oluşur."),
    ("users/*/appdata/local/unrealengine/common/deriveddatacache", true, Clean, "Unreal Engine önbelleği", "Projelerin silinmez, ama açılırken gölgelendiriciler yeniden derlenir; bu uzun sürebilir."),
    ("users/*/appdata/local/npm-cache", true, Clean, "npm önbelleği", "Paketler gerektiğinde yeniden indirilir."),
    ("users/*/appdata/local/pip/cache", true, Clean, "pip önbelleği", "Paketler gerektiğinde yeniden indirilir."),
    ("users/*/.gradle/caches", true, Clean, "Gradle önbelleği", "Paketler gerektiğinde yeniden indirilir."),
    ("program files*/steam/steamapps/shadercache", true, Clean, "Steam gölgelendirici önbelleği", "Önce Steam'i kapat. Yeniden oluşur."),
    ("steamlibrary/steamapps/shadercache", true, Clean, "Steam gölgelendirici önbelleği", "Önce Steam'i kapat. Yeniden oluşur."),

    // Games and engines live one level deeper than their launcher
    ("program files*/epic games/ue_*", true, Known, "Unreal Engine (Epic Games)", "Oyun geliştirme motoru. Kaldırmak için Epic Games Launcher > Unreal Engine > Kitaplık'ı kullan."),
    ("program files*/epic games/*", true, Known, "Epic Games oyunu", "Epic Games Launcher ile kurulmuş. Oradan kaldır."),
    ("program files*/steam/steamapps/common/*", true, Known, "Steam oyunu", "Steam ile kurulmuş. Steam > Kütüphane'den kaldır."),
    ("steamlibrary/steamapps/common/*", true, Known, "Steam oyunu", "Steam ile kurulmuş. Steam > Kütüphane'den kaldır."),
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
const APPS: &[(&str, &str, &str)] = &[
    ("7-zip", "7-Zip", "arşiv programı"),
    ("adobe", "Adobe", "Photoshop, Acrobat gibi programlar"),
    ("amd", "AMD", "ekran kartı yazılımı"),
    ("android", "Google Android", "Android geliştirme araçları"),
    ("anthropic*", "Anthropic", "Claude uygulaması"),
    ("apple*", "Apple", "iTunes, iCloud ve cihaz yedekleri"),
    ("asus*", "ASUS", "donanım yazılımı"),
    ("autodesk", "Autodesk", "tasarım programları"),
    ("battle.net", "Blizzard", "oyun başlatıcısı"),
    ("blender foundation", "Blender", "3B tasarım programı"),
    ("bravesoftware", "Brave", "internet tarayıcısı"),
    ("canon*", "Canon", "yazıcı ve tarayıcı yazılımı"),
    ("canva", "Canva", "tasarım programı"),
    ("claude*", "Anthropic", "Claude uygulaması"),
    ("code", "Microsoft VS Code", "kod düzenleyici"),
    ("cursor", "Cursor", "kod düzenleyici"),
    ("dell", "Dell", "donanım yazılımı"),
    ("discord", "Discord", "sohbet programı"),
    ("diskgrove", "DiskGrove", "bu programın ayarları"),
    ("docker*", "Docker", "yazılım geliştirme aracı"),
    ("dotnet", "Microsoft .NET", "birçok programın çalışması için gerekir"),
    ("dropbox", "Dropbox", "bulut depolama"),
    ("ea games", "Electronic Arts", "oyunlar"),
    ("electronic arts", "Electronic Arts", "oyunlar"),
    ("epic", "Epic Games", "oyun başlatıcısı"),
    ("epic games", "Epic Games", "oyunlar ve Unreal Engine"),
    ("epicgameslauncher", "Epic Games", "oyun başlatıcısı"),
    ("figma", "Figma", "tasarım programı"),
    ("git", "Git", "sürüm denetim aracı"),
    ("github*", "GitHub", "yazılım geliştirme aracı"),
    ("google", "Google", "Chrome, Drive gibi programlar"),
    ("hp", "HP", "donanım yazılımı"),
    ("intel", "Intel", "donanım sürücüleri"),
    ("java", "Oracle Java", "Java programlarının çalışması için gerekir"),
    ("jetbrains", "JetBrains", "yazılım geliştirme araçları"),
    ("lenovo", "Lenovo", "donanım yazılımı"),
    ("libreoffice", "LibreOffice", "ofis programları"),
    ("logitech", "Logitech", "fare ve klavye yazılımı"),
    ("microsoft*", "Microsoft", "Office, Edge, Visual Studio gibi programlar"),
    (".minecraft", "Minecraft", "oyun; kaydettiğin dünyalar da burada"),
    ("mojang*", "Mojang", "Minecraft"),
    ("mozilla*", "Mozilla", "Firefox tarayıcısı"),
    ("nodejs", "Node.js", "yazılım geliştirme aracı"),
    ("notion*", "Notion", "not programı"),
    ("npm", "npm", "yazılım geliştirme paketleri"),
    ("nvidia*", "NVIDIA", "ekran kartı yazılımı"),
    ("obs-studio", "OBS Studio", "ekran kaydı programı"),
    ("obsidian", "Obsidian", "not programı"),
    ("opera*", "Opera", "internet tarayıcısı"),
    ("oracle", "Oracle", "VirtualBox, Java gibi programlar"),
    ("python*", "Python", "yazılım geliştirme aracı"),
    ("realtek", "Realtek", "ses ve ağ sürücüleri"),
    ("riot games", "Riot Games", "League of Legends, Valorant"),
    ("roblox", "Roblox", "oyun"),
    ("rockstar games", "Rockstar Games", "GTA gibi oyunlar"),
    ("samsung*", "Samsung", "telefon ve donanım yazılımı"),
    ("slack", "Slack", "sohbet programı"),
    ("spotify", "Spotify", "müzik programı"),
    ("steam", "Valve Steam", "oyun başlatıcısı ve oyunlar"),
    ("teamviewer", "TeamViewer", "uzaktan bağlantı programı"),
    ("telegram desktop", "Telegram", "sohbet programı"),
    ("ubisoft*", "Ubisoft", "oyunlar"),
    ("unity*", "Unity", "oyun geliştirme motoru"),
    ("unrealengine", "Epic Games", "Unreal Engine verileri"),
    ("videolan", "VLC", "video oynatıcı"),
    ("whatsapp", "WhatsApp", "sohbet programı"),
    ("winrar", "WinRAR", "arşiv programı"),
    ("zoom*", "Zoom", "görüntülü görüşme programı"),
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
    best.map(|(_, r)| Advice { level: r.2, name: r.3.into(), text: r.4.into() })
}

fn app_advice(name: &str, program: bool) -> Advice {
    let how = if program {
        "Klasörü silme; Ayarlar > Uygulamalar'dan kaldır."
    } else {
        "Programın ayar ve verileri. Programı kullanıyorsan silme; kaldırdıysan bu klasör artık kalmış olabilir."
    };
    match APPS.iter().find(|a| matches(a.0, name)) {
        Some(&(_, title, what)) => Advice {
            level: Known,
            name: title.into(),
            text: format!("Bilinen yazılım: {what}. {how}"),
        },
        None => Advice {
            level: Unknown,
            name: "Tanınmayan program".into(),
            text: format!("\"{name}\" DiskGrove'un listesinde yok. Bu kötü olduğu anlamına gelmez; silmeden önce adını internette ara. {how}"),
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
