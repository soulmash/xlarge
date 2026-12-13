+++
id = "rules.about"
module = "rules"
lang = "tr"
title = "Bir değeri yanıtlayan kural tabloları"
screens = ["rules.list", "rules.one"]
asks = ["tutara göre kim onaylar", "müşteri grubu ve tutardan indirim", "kullanmadan önce kural tablosunu denemek", "ilk onay adımı tablodan"]
+++
Bir **kural tablosu**, adlandırdığınız girdilerden bir değeri yanıtlar — eşit, listede veya iki sayı arasında. İlk uyan satır kazanır; hiçbiri tutmazsa tablonun varsayılanı yanıtlar. Onay kademeleri ve kendi alanlarınız bir tabloyu okuyabilir.

## Nasıl yapılır
1. **Sistem** grubundan **Kural tabloları**nı açın ve **Yeni kural tablosu** deyin.
2. Bir **Ad** ve **Anahtar** verin, **Girdiler**i virgülle yazın; isteğe bağlı **Hiçbir satır tutmazsa** değerini koyun.
3. Tabloda **Satır ekle**: **Ne zaman**ı insanların söylediği gibi yazın (`amount between 0 and 999.99`, `group = gold`, satır başına bir koşul) ve **Yanıt**ı verin.
4. Bir onay kademesi veya alan kullanmadan önce **Tabloyu dene** ile örnek girdilerle bakın. **Onay kademeleri**nde tutar (veya başka girdiler) ilk karar vereni adlandıracaksa **Ya da ilk kararı kural tablosunun yanıtı verir** alanına tablonun anahtarını seçin.

## Bilmeniz gerekenler
- Satırlar gösterilen sırayla sorulur; koşulları tutan ilk satır yanıtlar.
- Bir kademe veya alanın hâlâ okuduğu tablo, onlardan çıkarılmadan silinemez.
- Tablo bir rol veya başka bir yanıt adlandırır; tutar eşiğini kendi başına koymaz — ikisi birden uygulanıyorsa kademenin kendi başlangıç tutarı kalır.
