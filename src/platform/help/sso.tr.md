+++
id = "identity.single_sign_on"
module = "identity"
lang = "tr"
title = "Şirket hesabıyla tek oturum açma"
screens = ["identity.single-sign-on", "auth.sign-in"]
asks = ["google workspace ile giriş", "microsoft entra id bağlamak", "tek oturum açma", "sso", "çalışanlar şirket hesabıyla girsin", "sağlayıcıya verilecek dönüş adresi nerede"]
+++
Sahip, çalışma alanının OpenID Connect sağlayıcısını (Google Workspace, Microsoft Entra ID, Keycloak ya da başka biri) bağlar; çalışanlar giriş ekranından şirket hesaplarıyla girer.

## Nasıl yapılır
1. **Sistem** altında **Tek oturum açma (SSO)**'yu açın. Orada gösterilen **dönüş adresini** kopyalayın.
2. Sağlayıcıda bu dönüş adresiyle bir web uygulaması kaydedin. Sağlayıcı size bir istemci kimliği ve bir istemci gizli anahtarı verir.
3. Buraya dönüp sağlayıcının adresini (`https://accounts.google.com` gibi), istemci kimliğini ve gizli anahtarı, düğmede görünecek adı ve e-posta alan adlarınızı (`acme.com.tr`) yazın, **Bağla**'ya basın. Ekran sağlayıcının yayımladıklarını gösterir.
4. Kişileri her zamanki gibi **Kişiler**'den davet edin. Giriş ekranında düğmenizin adıyla **ile devam et**'e basarlar.

## Bilmeniz gerekenler
- Bu yolla yalnızca burada daha önce davet edilmiş kişiler ve yalnızca yazdığınız alan adlarından bir adresle girebilir; giriş yaparak kimse oluşturulmaz.
- Davet edilmiş biri ilk tek oturum açmasıyla, kod gerekmeden katılmayı tamamlar.
- İlk giriş hesabı sağlayıcıdaki kişiye bağlar; o adres sonradan sağlayıcıda başkasına verilirse hesabı açmaz.
- Uygulamadan kod kullanan biri yine koddan sorulur.
- Parolalar ve e-postayla gelen kodlar çalışmaya devam eder; sağlayıcı çökse de çalışma alanının dışında kalmazsınız.
- Gizli anahtar bir daha gösterilmez. Düğmenin adını ya da alan adlarını değiştirmek için formu yeniden doldurun, gizli anahtarı boş bırakın.
- Microsoft Entra ID adresin doğrulandığını kendi bilgisiyle söyler: uygulama kaydında isteğe bağlı `email` ve `xms_edov` bilgilerini ekleyin ve alan adınızı orada doğrulayın.
- Sunucunun bir mühür anahtarına ve kendi genel adresine ihtiyacı vardır; yoksa ekran bunu söyler.
