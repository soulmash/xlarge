+++
id = "purchase.rfq"
module = "purchase"
lang = "tr"
title = "Birkaç tedarikçiden fiyat istemek ve birini seçmek"
screens = ["purchase.rfqs", "purchase.rfq", "purchase.rfq_quote"]
asks = ["Tedarikçilerin fiyatlarını nasıl karşılaştırırım?", "Birkaç tedarikçiden nasıl teklif isterim?", "En iyi teklifi nasıl seçip sipariş veririm?", "Seçtiğim teklifi değiştirebilir miyim?"]
+++
Teklif talebi, tek bir şeyi birkaç tedarikçiye sorar ve tekliflerini yan yana koyar. Taslak olarak hazırlanır, tekliflere açılır, her tedarikçinin teklifi eklenir, biri seçilir ve satın alma siparişi ondan açılır.

## Nasıl yapılır
1. Menüde **Ticari** altında **Teklif talepleri**'ni açın ve **Yeni teklif talebi**'ne tıklayın.
2. **Ürün** ve **Miktar**'ı, isterseniz **Gerektiği gün** ile **Not**'u girip yine **Yeni teklif talebi**'ne tıklayın. Bir taslak açılır.
3. Bir ürün daha için **Satır ekle**'ye tıklayıp **Ürün**, **Miktar** ve **Birim**'i girin.
4. **Tekliflere aç**'a tıklayın. Bir tedarikçinin görmesini isterseniz **Talebi e-posta ile gönder**'e tıklayın, **Tedarikçi**'yi seçin ve her yeni tedarikçi için yeniden gönderin.
5. Bir tedarikçi yanıt verince **Teklif ekle**'ye tıklayın. **Tedarikçi**'yi seçin, **Birim fiyat**, **Teslim süresi (gün)** ve **Not**'u girip yine **Teklif ekle**'ye tıklayın. Her teklif listede görünür; **Satır satır** hepsini yan yana gösterir ve **En ucuz** işaretlenir.
6. Bir teklife tıklayın, sonra **Bu teklifi seç**'e tıklayın. Talep **Verildi** olur ve teklif **Seçilen** olarak görünür.
7. Talebe dönüp **Satın alma siparişi aç**'a tıklayın. Seçilen tedarikçi için bir satın alma siparişi taslağı açılır; notunda talebin numarası yazar.
8. Artık gerekmeyen bir talep **Kapat** ile kapatılır.

## Bilmeniz gerekenler
- Liste en yeniden başlar ve **Kapalı** olanları göstermez. Onları görmek için bir **Durum** seçin (**Taslak**, **Tekliflere açık**, **Verildi**, **Kapalı** ya da **Hepsi**) ve **Göster**'e tıklayın.
- Ek satırlar yalnız talep taslakken eklenir: **Ek satırlar yalnız talep taslakken eklenir.**
- Teklif yalnız talep **Tekliflere açık** iken alınır: **Teklif yalnız talep açıkken alınır.** Bir teklif her ek satırı da sırayla fiyatlar: **Bir teklif her ek satırı sırayla fiyatlar.** Fiyat ve gün sıfırın altında olamaz.
- Satın alma siparişi açılmadıkça ilk teklifin yerine başka bir teklif seçilebilir; seçim o zaman ona geçer. Sipariş açıldıktan sonra seçim değişmez: **Satın alma siparişi açıldı; seçim değişmez.** Hiçbir teklif seçilmeden sipariş istenirse reddedilir: **Önce bir teklif seçin.**
- Satın alma siparişini yalnız **Verildi** durumundaki talep ve bir kez açar: **Siparişi yalnız verilmiş talep, bir kez açar.** Sipariş bir taslaktır; satırları seçilen teklifin fiyatlarını taşır ve her sipariş gibi onaya gönderilir.
- Teklif talebi saklanır, silinmez: **Teklif talebi saklanır, silinmez.** Bunun yerine kapatılır. Kapalı talep yeni teklif almaz ve yeniden açılamaz.
- **Talebi e-posta ile gönder** yalnız talep **Tekliflere açık** iken çalışır: **Yalnız teklife açık bir talep tedarikçiye e-posta ile gönderilir.**
- Siz bakarken başkası talebi değiştirdiyse yeniden açmanız söylenir: **Siz bakarken biri bunu değiştirdi. Görmek için yeniden açın.**
- Ekranları görmek satın almayı okuma iznini; yazmak, açmak, teklif eklemek, seçmek, sipariş açmak ve kapatmak satın almada yazma iznini ister.
- Talep, yazıldığı şirketindir. Başka bir şirket onu listelemez ve açamaz: **Böyle bir teklif talebi yok.**
