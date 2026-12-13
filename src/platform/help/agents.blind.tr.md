+++
id = "agents.blind"
module = "agents"
lang = "tr"
title = "Gizli mod: model ne görür, ne görmez?"
screens = ["shell.dashboard"]
asks = ["gizli mod nedir", "model verilerimi görüyor mu", "modele ne gönderiliyor", "tam mod ne zaman", "asistanın sınırları ne"]
+++
**Gizli mod** YerlyBot'un varsayılan ve ücretsiz çalışma biçimidir. Model, işletmenizin kayıtlarını görmez; yalnızca sorunuzu ve hangi araçları kullanabileceğini görür. Buna **model verinizi görmez** denir.

## Model ne görür
- Sizin yazdığınız sözleri; ama içindeki kişi, ürün ve firma adları, e-posta, telefon, IBAN, vergi ve kimlik numaraları, plaka, kart numarası ve uzun sayılar bir **referansa** dönüşerek. Model `@n1` gibi bir işaret görür, adı değil.
- Kullanabileceği araçların **adlarını** ve kısa açıklamalarını.
- Her adımdan sonra yalnızca üç şeyi: işin **yapıldığını**, bir **referansı** ve kaç **kayıt** olduğunu.

## Model ne görmez
- Kayıtlarınızın içindeki hiçbir değeri: ad, tutar, telefon, adres, not, satır.
- Bir aracın verdiği cevabı. Raporlar ve listeler sizin ekranınızda çizilir; model onları okumaz.
- Başka bir çalışma alanının hiçbir şeyini.

## Modele gönderilen
Her cevabın altında **Modele gönderilen** bağlantısı vardır. Açtığınızda o soru için modelin gördüğü her şeyi okursunuz: sözlerinizin gizli moddaki hâli, araç çağrıları ve modele söylenen "yapıldı / referans / kayıt sayısı" satırları, araçların adları. Bu kayıt **30 gün** konuşmayla birlikte saklanır ve **yalnızca soruyu soran kişi** okuyabilir. İşletmenin sahibi, başka bir kişi, bir ajan anahtarı ya da şirket kapısı okuyamaz. Şirket konsolu yalnızca sayıları görür, metni görmez.

## Sınırlar
- Demoda bir kişi saatte **30**, günde **200** soru sorabilir; bir çalışma alanı günde **2.000** soru sorabilir.
- Bir sorunun bir üst sınırı ve **60 saniyelik** bir bütçesi vardır.
- Sağlayıcı kapalıysa ya da sınır dolduysa kutu bunu sade bir dille söyler; döngüde yeniden denemez. Yardım yazılarına ya da **Ekibe yaz**'a gidebilirsiniz.
- Gizli modda modelin gördüğü sözler yine de sunucudan çıkar. Bu yüzden her istek, kayıt değerleri ve kişisel kalıplar için ayrıca taranır; bir değer bulunursa istek gönderilmez.

## Tam mod
**Tam mod** henüz yok; düğmesi **Yakında** der. İleride ücretli bir sağlayıcıyla, veriyi eğitimde kullanmayan ve veri işleme sözleşmesi imzalayan bir sürüm olarak gelecek. O güne kadar herkes Gizli modda çalışır ve şirketin modelinde düzey asla Gizli modun üstüne çıkmaz.
