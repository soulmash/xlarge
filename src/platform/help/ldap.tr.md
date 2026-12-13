+++
id = "identity.ldap"
module = "identity"
lang = "tr"
title = "Dizin ile giriş"
screens = ["identity.ldap", "auth.sign-in"]
asks = ["active directory ile giriş", "ldap bağla", "dizin grubunu role bağla"]
+++
Sahip, çalışma alanının LDAP veya Active Directory dizinini bağlar. Kişiler bundan sonra dizinin tuttuğu parola ile girer. İlk girişte burada bir hesap açılır. Bir grup bir role bağlanır. Kişiden yalnız dizindeki adı saklanır.

## Nasıl
1. **Sistem** altında **Dizin ile giriş** ekranını açın.
2. Dizinin adresini yazın (`ldaps://directory.acme.example`). Adresin içine parola koymayın.
3. **Önce ara, sonra giriş** seçin ve arama kökünü, `{email}` içeren süzgeci, hizmet hesabını ve parolasını yazın. Ya da **Kişinin adıyla** seçin ve `{email}` içeren bir ad yazın, örneğin `uid={email},ou=people,dc=acme,dc=example`.
4. Her grubu bir role bağlayıp **Grubu bağla** deyin. Hiçbirine girmeyen kişi personel olur. Son sahip, sahip olmaktan çıkarılmaz.

## Bilmekte yarar var
- Dizinin reddettiği parola burada tutulan parolayı da dener. Dizin yanıt vermezse bu açık bir hatadır. Dizinde olmayan kişi yine de girebilir.
- Hizmet parolası mühürlenir ve bir daha gösterilmez. Boş bırakmak tutulanı korur. Dışa aktarma onu taşımaz.
- Saklanan yalnız kişinin dizindeki adıdır: parola değil, gruplar da değil.
- Uygulamasından kod kullanan kişiden kod yine istenir.
- Bir hesap silinince dizindeki adı da silinir.
