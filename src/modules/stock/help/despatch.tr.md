+++
id = "stock.despatch"
module = "stock"
lang = "tr"
title = "İrsaliyenin dosyası"
screens = ["stock.delivery"]
asks = ["e-irsaliye indir", "e-irsaliye dosyası nerede", "irsaliye gönder"]
+++
Bir irsaliye, verildiği IRS numarasını ve bastığı PDF'i korur. Bunların yanında irsaliye bir dosya indirir. Dosyanın kimliği irsaliyenin kendi kimliğidir, numarası mali seridir. Bu bir GİB e-İrsaliyesi değildir.

## Nasıl yapılır
1. İrsaliyeyi **İrsaliyeler** listesinden açın.
2. **İndir**, eskisi gibi PDF basar. İrsaliyenin numarası değişmez.
3. **Dosyayı indir**, irsaliyenin dosyasını kaydeder. Yeniden yazmak aynı baytları kaydeder. Satıcı, kayıtlı mali kimliktir. Satırı olmayan irsaliyenin dosyası yoktur.

## Bilmeniz gerekenler
- Tarihli paket bu üründe yoktur, bu yüzden dosya bu ürünün kendi adlarını kullanır. Ekran bunun bir GİB e-İrsaliyesi olmadığını söyler.
- İrsaliyede gönder düğmesi ve gönderim durumu yoktur. Bu depoda yayımlanmış bir yükleme yolu yoktur.
- Seri EIR ile başlar: üç harf, yıl ve dokuz hane. Mali kimlikteki anahtarın açık olması gerekmez. İrsaliye ve PDF'i onu beklemez.
