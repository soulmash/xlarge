+++
id = "products.add"
module = "products"
lang = "tr"
title = "Ürün eklemek"
screens = ["products.list", "products.form", "products.product"]
asks = ["Yeni malzeme kartı nasıl açılır?", "Ürün kodunu yanlış yazdım, nasıl değiştiririm?", "Ürüne satış fiyatı nereden verilir?"]
+++
Ürünler, çalışma alanınızın aldığı, sattığı, stokta tuttuğu ya da test ettiği şeylerdir. Stok hareketleri, teklif ve fatura satırları bir ürüne bağlanır. Ürün eklemek sahip, yönetici, operatör ve muhasebe rolündekilerin işidir.

## Nasıl yapılır
1. Menüde **Ticari** altında **Ürünler**'i açın.
2. **Ürün ekle**'ye tıklayın; **Yeni ürün** formu açılır.
3. **Stok kodu** ve **Ad** alanlarını doldurun.
4. **Birim** listesinden ürünün sayıldığı birimi seçin (KG ya da PCS gibi).
5. **Tür** olarak **Stoklu**, **Sarf** ya da **Hizmet** seçin.
6. Varsa **Barkod** ve **GTİP** alanlarını doldurun.
7. **Kaydet**'e tıklayın. Ürünü açmak için listedeki satırına tıklayın; bir değeri düzeltmek için üzerine tıklamanız yeterli.

## Bilmeniz gerekenler
- Stok kodu, büyük ya da küçük harfle yazılmış olsun, çalışma alanında tektir ve kaydedildikten sonra değiştirilemez. Yanlış girildiyse ürünü arşivleyip yenisini açın.
- Bir barkod yalnızca bir ürüne ait olabilir.
- GTİP tam on iki hanedir; eksik ya da fazla hane reddedilir.
- Ürün stokta hareket ettikten sonra birimi değiştirilemez ve hizmete çevrilemez.
- **Faturalama** sipariş miktarıdır; teslim edilen miktarı seçerseniz fatura yalnızca teslim edileni alır.
- **Web sitesi açıklaması** mağazanın gösterdiği metindir. Bir ürün alternatif ve aksesuar ürünler de adlandırabilir. Mağaza onları da gösterir.
- Ürün silinmez; **Arşivle** ile kullanımdan kalkar, **Geri al** ile geri gelir.
- Ürün ekranındaki **Satış** kartına liste fiyatını ve KDV oranını, **Stok** kartına yeniden sipariş noktasını yazabilirsiniz.
- Etiket bir addır; bir ürün birden çoğunu taşıyabilir. Yeni bir küme vermek eskisinin yerini alır. Etiket silinmez, arşivlenir.
