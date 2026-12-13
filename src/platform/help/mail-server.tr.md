+++
id = "mail.server"
module = "mail"
lang = "tr"
title = "Kendi posta sunucunuz"
screens = ["mail.server"]
asks = ["smtp ayarı", "kendi posta sunucumuzu kullanmak", "e-postalar gitmiyor", "deneme e-postası gönder", "smtp için hangi port", "smtp parolasını değiştir"]
+++
Kendi sunucunuzda sahip, çalışma alanının e-postalarının geçeceği posta sunucusunu girer: müşterilere raporlar, giriş kodları ve davetler. Barındırılan hizmette hizmetin kendi posta sunucusu kullanılır, burada girilmez.

## Nasıl yapılır
1. Menüde **Sistem** altında **Posta sunucusu**'nu açın.
2. Yalnız sunucunun adını yazın, örneğin `smtp.acme.example`, ve **Port**'u: genelde **STARTTLS** ile 587 ya da **Baştan TLS** ile 465.
3. **Hesap** ve **Parola**'yı, e-postaların **gönderen adresini** yazın. **Kaydet**'e basın.
4. **Bana deneme e-postası gönder**'e basın. Kendi adresinize gider; ekran posta sunucusunun ne cevap verdiğini söyler.

## Bilmekte fayda var
- Parola mühürlü saklanır ve bir daha gösterilmez; ekran yalnız saklı olduğunu söyler. Tutmak için kutuyu boş bırakın, değiştirmek için yenisini yazın.
- Gmail ve Outlook parola yerine mühürlü bir yenileme anahtarıyla girer. Erişim anahtarı süresi dolmadan yenilenir. Sağlayıcının geri aldığı izin açık bir hatadır; sahip yeni bir yenileme anahtarı girer. İzni tutmak için istemci sırrını ve yenileme anahtarını birlikte boş bırakın.
- Şifreleme olarak **Yok**, yalnız kendi ağınızda hesap istemeyen bir aktarıcı içindir: parola ağdan hiçbir zaman şifresiz geçmez.
- Sunucuyu çalıştıran kişi ayarlarda bir posta sunucusu belirlediyse bütün e-postalar oradan gider ve ekran bunu söyler.
- Reddedilen bir parolayı deneme e-postası hemen söyler. Bu arada bekleyen e-postalar yeniden denenir; hesabı düzeltin, giderler.
