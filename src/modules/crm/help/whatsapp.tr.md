+++
id = "crm.whatsapp"
module = "crm"
lang = "tr"
title = "Müşteri adayında ve fırsatta WhatsApp"
screens = ["crm.whatsapp", "crm.lead", "crm.deal"]
asks = ["WhatsApp'tan bir müşteriye nasıl yanıt veririm", "bir WhatsApp mesajına ne kadar süre yanıt verebilirim", "WhatsApp mesajlarını kim öder", "WhatsApp'ı nasıl kurarım", "gönder düğmesi neden kapalı"]
+++
WhatsApp, müşterinin mesajlarını numarasının ait olduğu müşteri adayında ve o adayın açtığı fırsatta gösterir. Çalışma alanının bilmediği bir numara, ilk aşamada **WhatsApp** kaynaklı bir müşteri adayı olur ve yöneticilere bir kez haber verilir. Aynı konuşma başka bir fırsatta görünmez.

## Kurulum
1. Menüde **Sistem** altında **WhatsApp**'ı açın.
2. Sahip anahtarı açar; bu sunucunun herkese açık `https` adresini ve Meta uygulamasındaki **Telefon numarası kimliği**, **Erişim anahtarı**, **Uygulama sırrı** ve **Doğrulama anahtarını** verir.
3. Anahtarlar ve uygulama sırrı bu sunucunun mühür anahtarıyla saklanır ve bir daha gösterilmez. Mühür anahtarı olmayan sunucu bağlantı sunmaz. Anahtar açılana kadar hiçbir şey gönderilmez ve eski **WhatsApp'tan yaz** bağlantısı kalır.

## Kim öder
- Çalışma alanı, açtığı WhatsApp Business hesabında doğrudan Meta'ya öder. XL mesaj satmaz ve müşterinin sözlerini Yerly'nin hesabından geçirmez.
- Çalışma alanının Meta hesabında bir ödeme yöntemi olmalıdır; yoksa yanıtları teslim edilmeyebilir.
- Bir yanıt hizmet mesajıdır: 1 Ekim 2026'dan beri her numara için ayda ilk 1.000 mesaj ücretsizdir, sonrakiler Meta'nın tarifesinden ücretlendirilir. Müşterinin kendi mesajları ücretsizdir.
- Meta tarifeleri her çeyrekte değiştirebilir. Kurulum ekranı Meta'nın tarife tablosuna bağlanır ve kendi başına bir tutar yazmaz.
- Meta, müşterinin numarasını verdiğini ve mesaj almaya razı olduğunu şart koşar. Bu rıza çalışma alanının görevidir.

## 24 saatlik pencere
- Bir yanıt, müşterinin son mesajından sonraki 24 saat içinde gidebilir. Onlardan gelen her yeni mesaj pencereyi yeniden açar.
- Kart, ne kadar süre kaldığını gösterir. Pencere kapandığında gönder düğmesi kapalıdır ve nedenini söyler. Sunucu da pencereyi denetler; geç kalan gönderim reddedilir ve Meta çağrılmaz.
- Bu sürümde şablon yoktur. İşletme panelden bir konuşma başlatamaz: ilk mesaj için, ya da 24 saatten uzun süredir susan bir müşteri için eski **WhatsApp'tan yaz** bağlantısı panelin dışında açılır.

## Kim yazdı
- Meta, kişiyi telefon numarasıyla, işletmeye özel bir kullanıcı kimliğiyle ya da ikisiyle birden adlandırabilir. Konuşma ikisini de saklar. Sonradan gelen bir numara aynı konuşmaya ve müşteri adayına yazılır, ikincisini açmaz.
- Yanıt, konuşmada kullanıcı kimliği varsa ona, yoksa numaraya gider.
- Numarası olmayan bir konuşma, mesajın taşıdığı profil adını gösterir ve **WhatsApp'tan yaz** bağlantısını çizmez, çünkü o bağlantı bir numara ister.

## Kişisel veriler
- Numara, kullanıcı kimliği, mesajın taşıdığı profil adı ve metin kişiseldir. Bildirilir, bir dışa aktarımda tutulur ve müşteri adayıyla birlikte silinir; adayın başlığı kalır.
- Zincir, bir mesajın alındığını ya da gönderildiğini kaydeder; sözlerini asla.

Hiçbir şey kendi kendine göndermez. Bir kişi gönder'e basar. Aşama robotu ve her iş reddedilir.
