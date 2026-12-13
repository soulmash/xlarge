+++
id = "agents.memory"
module = "agents"
lang = "tr"
title = "Asistanın sakladıkları: konuşmalar, hatırladıkları, talimatlar, taslaklar"
screens = ["agents.conversations", "agents.conversation", "agents.memory", "agents.instructions"]
asks = ["asistanla eski konuşmalarımı görmek", "asistana bir şey hatırlatmak", "yapay zekaya işimizi anlatmak", "bu metni yapay zekayla yazmak"]
+++
**Asistan**'a yaptığınız her istek, yalnız sizin görebildiğiniz bir konuşmada saklanır. Bir konuşmaya dönüp devam edebilirsiniz; asistan önce söylenenleri okur. Ona sizinle ilgili neyi hatırlaması gerektiğini de söyleyebilirsiniz; çalışma alanının sahibi de işin ne olduğunu anlatabilir.

## Nasıl yapılır
1. **Ana iş süreçleri** grubundan **Asistanla konuşmalarım**'ı açın. En son konuştuğunuz en üsttedir. Okumak için birini açın.
2. Devam etmek için **Asistanın yapabilecekleri**'nden seçin, **Ne yapsın?** alanına yazın ve **Sor**'a basın. Silmek için **Konuşmayı sil**'e basın.
3. **Hesap** grubundan **Asistanın hatırladıkları**'nı açın, "Türkçe yanıt ver" gibi bir şey yazıp **Bunu hatırla**'ya basın. Her istekle gönderilir. Silmek için **Hangisi**'nden seçip **Unut**'a basın.
4. Bir kutunun altında **Asistanla taslak yaz** varsa metnin ne söylemesi gerektiğini kutuya yazın ve düğmeye basın. Kutu ilk bir sürümle dolar. Okuyun, değiştirin ve formu her zamanki gibi kaydedin.

## Sahip için
- **Sistem** grubundaki **Asistanın talimatları**, çalışma alanının kendi talimatlarını tutar: işin ne sattığı, hangi üslupla yazılacağı gibi. Ürünün kendi talimatlarından sonra gelir, onların yerine geçmez. Her sürüm saklanır; her konuşma hangi sürümle çalıştığını kaydeder.
- Aynı ekrandaki **Bir konuşmanın saklandığı gün**, bir konuşmanın son kullanımından sonra ne kadar kalacağını belirler: siz değiştirmedikçe doksan gün. Daha eskiler her gece silinir.

## Bilmekte yarar var
- Konuşmalarınızı sahip de dahil kimse görmez. Hesabınız silinince onlar da silinir.
- Bir konuşma yazdığınızı, asistanın yanıtını ve attığı adımları saklar. Bir adımın bir kayıttan okuduğunu asla saklamaz.
- Taslak, formu kaydetmedikçe kaydedilmez. Tanımlı bir model yoksa düğme bunu söyler.
