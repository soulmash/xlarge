+++
id = "identity.access"
module = "identity"
lang = "tr"
title = "Kim neyi açabilir, duyurular ve dört göz"
screens = ["identity.person", "identity.module_access", "notify.broadcast_form"]
asks = ["bir kişi bir modülü neden göremiyor", "geçici çalışana yalnız numuneleri açmak", "herkese duyuru göndermek", "rol değişikliğine ikinci onay"]
+++
Sahip ve yöneticiler bir kişiyi seçili modüllere daraltabilir, kişinin hangi modülü neden açabildiğini görür, herkese ya da bir kişiye duyuru yazar.

## Nasıl yapılır
1. **Kişiler**'de kişiyi açın. **Açabildiği modüller** kartı her modülü, açıp açamadığını ve nedenini gösterir.
2. Bir modülü kişiye kapatmak için satırına tıklayın ve **Bu kişiye kapat** deyin; geri açmak için aynı ekranda **Yeniden aç** deyin.
3. Duyuru için **Bildirimler** ekranında **Duyuru yaz**'a basın; **Kime** boş kalırsa çalışma alanındaki herkese gider.
4. Rol değişikliği, hesap kapatma ya da modül daraltma için ikinci bir onay isterseniz **Onay kademeleri** ekranında bu konuya bir katman ekleyin.

## Bilmeniz gerekenler
- Sahip ve yöneticiler hiçbir modülden alıkonmaz; bir yönetici başka bir yöneticiyi daraltamaz.
- Daraltma kişinin açık oturumlarında bir sonraki tıklamada geçerli olur; oturumu kapatmaya gerek yoktur.
- Ajanlar, kişinin adına çalıştıklarında aynı modüllerle sınırlıdır.
- Onay katmanı yoksa değişiklik hemen olur; varsa istek onaylayanların kutusunda bekler ve isteyen kişi kendi isteğini onaylayamaz.
- Duyuru düz metindir, en çok beş yüz karakterdir ve kimin yazdığını söyler.
- Sahip, kişinin ekranında role ek olarak tek bir yetki ekler ve aynı listeden kaldırır.
- Sahip bir yöneticiye tarihe kadar, saate kadar ya da sonu olmadan vekâlet verir ve aynı ekrandan geri alır; kişinin ekranı ile kişiler listesi vekâletin sürdüğünü ve ne zamana kadar olduğunu söyler.
- Vekâlet, onu veren sahiple biter: o sahibin hesabı kapanınca ya da sahiplikten çıkınca, hemen ya da onaylayanın onayıyla, yönetici onun yetkisinden hiçbir şey taşımaz.
