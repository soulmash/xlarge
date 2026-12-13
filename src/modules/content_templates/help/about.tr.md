+++
id = "content_templates.about"
module = "content_templates"
lang = "tr"
title = "Hazır metinler: tekrar tekrar yazdıklarınız"
screens = ["content_templates.texts", "content_templates.text", "sales.quote"]
asks = ["teklif koşullarımızı hazır metin olarak kaydet", "koşulları teklife ekle", "hangi yer tutucuları kullanabilirim"]
+++
**Hazır metin** tekrar tekrar kullandığınız bir metindir — teklif koşulları, bir hatırlatma, bir teşekkür —; tek bir kayıt türü ve tek bir dil içindir, **yer tutucuları** o kayıttan doldurulur.

## Nasıl yapılır
1. **Sistem** grubunda **Hazır metinler**'i açıp **Yeni hazır metin**'e basın: **Başlık**, **Ne için** olduğu (teklif, fatura, iş ortağı...), **Dil** ve **Metin**.
2. Yer tutucuları süslü parantezle yazın: `{quote.partner}`, `{quote.code}`, `{today}`. Metnin ekranı türünün kullanabileceği her yer tutucuyu listeler.
3. Bir teklifte notunu açıp **Hazır metin ekle**'den seçin: metin, teklifin kendi bilgileriyle eklenir.

## Bilmekte yarar var
- Türün sahip olmadığı bir yer tutucu, metin kaydedilirken reddedilir.
- Hiçbir şeyin doldurmadığı bir yer tutucu — geçerlilik günü olmayan bir teklif — yazıldığı gibi kalır, ekran onu söyler ki elle doldurun.
- Kutunun ait olduğu kaydı kaydedene kadar hiçbir şey kaydedilmez.
