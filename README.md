# Vega

Windows ve Linux için hızlı ekran görüntüsü aracı. **Win+Shift+S**'e basarsın, ekrandan istediğin yeri seçersin, görüntü kopyalanır. Ctrl+V ile istediğin yere yapıştırırsın.

Windows'un kendi aracının yavaş açılması ve tam ekran oyunlarda siyah görüntü verebilmesi yüzünden yapıldı. Rust ile yazıldı, tek dosyadır, kurulum istemez.

## İndir

### Windows

**[vega.exe'yi indir](https://github.com/REGOOZA/vega/releases/latest/download/vega.exe)** ve çift tıkla. Bu kadar.

Rust, SDK ya da başka bir program kurman gerekmez. 64 bit Windows 10 ve 11 içindir.

İlk açılışta Windows "bilgisayarınızı korudu" diye uyarabilir, çünkü program ücretli bir imza taşımıyor. **Ek bilgi**, sonra **Yine de çalıştır** dersen açılır.

### Linux

**[vega-linux'u indir](https://github.com/REGOOZA/vega/releases/latest/download/vega-linux)**, indirdiğin klasörde şunu çalıştır:

```
chmod +x vega-linux && ./vega-linux --kur
```

Vega uygulama menüne ve başlangıca eklenir. Yönetici parolası istemez. 64 bit (x86_64) dağıtımlar içindir. Kaldırmak için: `~/.local/bin/vega --kaldir`

Kısayol **Super+Shift+S**'dir (Super, Windows tuşu):

| Masaüstün | Kısayol |
|---|---|
| X11 | Kendiliğinden çalışır |
| Wayland, GNOME (Ubuntu gibi) | `--kur` senin yerine ekler |
| Wayland, KDE ve ötekiler | Klavye ayarlarında `~/.local/bin/vega --cek` komutuna sen verirsin |

Windows sürümünden farkları: saatin yanında simgesi yoktur, yalnız PNG kaydeder, oyunlar için ayrı bir çekim yolu yoktur. Wayland'da tek tıklama pencereyi değil ekranın tümünü alır, ilk çekimde masaüstün izin sorabilir.

## Ne işe yarar?

- **Ekranın istediğin yerini kopyalar.** Alan, pencere ya da tüm ekran seçebilirsin.
- **İki ekranda birden çalışır.** Seçimi birinci ekrandan ikinciye kadar uzatabilirsin.
- **Tam ekran oyunların görüntüsünü almak için ayrı bir yol kullanır.** Görüntüyü ekran kartından alır, oyunun içine karışmaz.
- **Diski doldurmaz.** Sen kaydetmedikçe hiçbir dosya oluşturmaz, görüntü yalnız panoya kopyalanır.
- **İnternete hiçbir şey göndermez.**

## Nasıl kullanılır?

1. Windows'ta `vega.exe`'yi aç. Saatin yanındaki simgelerin arasında bekler.
2. **Win+Shift+S**'e bas. Ekran kararır, seçim başlar.
3. İstediğin yeri seç:

| Ne yaparsan | Ne olur |
|---|---|
| Fareyle sürükle | O alanı alır |
| Bir pencereye tıkla | O pencereyi alır |
| Enter | İmlecin olduğu ekranın tümünü alır |
| Esc ya da sağ tık | Vazgeçer |

4. **Ctrl+V** ile yapıştır.

### Köşedeki küçük kart

Seçimden sonra görüntü küçük, saydam bir kart olarak köşeye uçar.

- **Kaydet…** düğmesi nereye kaydedeceğini sorar (PNG ya da JPEG).
- Kartı **sağa sürüklersen** kapanır. Dokunmazsan birkaç saniye sonra kendisi kapanır.

### Tam ekran oyunda

Oyun ekranı tümüyle ele geçirmişse Win+Shift+S seçim açmaz, oyunun tüm ekranını hemen kopyalar. Alan seçmek istersen saatin yanındaki simgeye tıkla; bu, oyunu simge durumuna indirir. Kenarlıksız pencere modunda normal seçim çalışır.

### Windows ile başlatma

Simgeye sağ tıkla, **Windows ile başlat**'ı işaretle. Linux'ta `--kur` bunu kendisi yapar.

## Bilmekte yarar var

- Vega açıkken Win+Shift+S'i Windows'un aracından devralır. Vega'yı kapatınca kısayol Windows'a döner.
- Kısayolu yakalamak için klavyeyi dinler, ama yalnız bu birleşime ve seçim açıkken Esc ile Enter'a bakar. Bastığın tuşları kaydetmez, hiçbir yere göndermez.
- Yönetici olarak çalışan bir pencere öndeyken kısayol çalışmayabilir. O zaman simgeye tıkla.
- Arayüz Windows'un diline göre Türkçe ya da İngilizcedir.

## Kodu kendin derlemek istersen

Programı kullanmak için bu bölüm gerekmez. Yalnız kodu değiştirecekler için: Windows, Rust (MSVC) ve Windows SDK kurulu olmalı.

```
cargo build --release
```

Program `target\release\vega.exe` olarak çıkar. Linux sürümünün kodu `linux` klasöründedir, aynı komutla orada derlenir.
