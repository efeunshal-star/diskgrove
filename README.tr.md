<img src="assets/icon.png" width="72" alt="">

# DiskGrove

[English](README.md) | **Türkçe**

Windows diskinde neyin yer kapladığını gösteren, ücretsiz ve açık kaynak program. Türkçe ve
İngilizce, reklamsız, kurulum gerektirmez. Rust ve [egui](https://github.com/emilk/egui) ile yazıldı.

*A free, open-source disk space analyser for Windows with a folder tree, a treemap and fast
NTFS scanning. In English and Turkish.*

**[Son sürümü indir](https://github.com/efeunshal-star/diskgrove/releases/latest)**: zip'i çıkar,
`DiskGrove.exe` dosyasını aç.

![Açık tema](assets/light.png)
![Koyu tema](assets/dark.png)

*Görüntüler örnek verilerle hazırlandı.*

## Neler yapar

- **Klasör ağacı:** en çok yer kaplayan üstte
- **Harita:** her kutu bir dosya; çift tıkla klasöre gir
- **En büyük 100 dosya** ve **dosya türleri**
- **Temizlik:** yer açılabilecek bilinen önbellek ve geçici dosyalar
- **Hızlı tarama:** yönetici izniyle NTFS dosya tablosunu (MFT) doğrudan okur. GitHub'ın Windows makinesinde
  1,18 milyon dosya 10 saniye sürdü; klasör klasör tarama 30 saniyede 92 bin dosyaya ulaştı
- **Geri Dönüşüm Kutusu'na taşıma:** önce sorar, sistem dosyalarına dokunmaz
- Sistemle aynı, açık ya da koyu tema
- **Türkçe ve İngilizce:** Windows'un dilini izler, Ayarlar'dan değiştirilir

## İşaretler

| Renk | Anlamı |
|---|---|
| Kırmızı | Silme: Windows bozulur ya da kişisel verin gider |
| Sarı | Bilinen bir program, Ayarlar > Uygulamalar'dan kaldır |
| Gri | Tanınmayan program, silmeden önce araştır |
| Yeşil | Yer açmak için silinebilir |

İşareti olmayan dosya için kural yoktur; bu, silmenin güvenli olduğu anlamına gelmez. Kurallar
[`src/advice.rs`](src/advice.rs) dosyasında. Eksik bir program görürsen issue aç.

## Sık sorulanlar

**Windows "bilgisayarınızı korudu" diyor.** Program imzalı değil. "Ek bilgi" > "Yine de çalıştır".

**Neden yönetici izni istiyor?** İstemek zorunda değil. Windows dosya tablosunu yalnızca
yöneticiye okutur; izin vermezsen klasörler tek tek taranır, sadece daha yavaş olur.

**Verilerim bir yere gidiyor mu?** Hayır. Program internete bağlanmaz. Yalnızca ayarlarını
`%APPDATA%\DiskGrove` klasörüne yazar.

**Boyutlar neden Windows'un gösterdiğinden farklı?** Dosyanın boyutu gösterilir, diskte kapladığı
alan değil. Yalnızca bulutta duran OneDrive dosyaları 0 sayılır. Birden çok adı olan dosyalar
(`Windows\WinSxS`) hızlı taramada bir kez, normal taramada her adı için sayılır.

## Derleme

```
cargo build --release
cargo test
```

Gerçek diski ve Geri Dönüşüm Kutusu'nu deneyen testler yönetici ister:
`cargo test live_ -- --ignored --nocapture --test-threads=1`

## Lisans

[MIT](LICENSE)
