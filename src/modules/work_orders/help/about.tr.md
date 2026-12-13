+++
id = "work_orders.about"
module = "work_orders"
lang = "tr"
title = "İş emirleri: kişilere verilen ve bir başkasınca kapatılan işler"
screens = ["work_orders.list", "work_orders.order", "work_orders.of_card"]
asks = ["bir işi iki kişiye vermek", "kendi işimi neden kapatamıyorum", "hangi işler gecikti"]
+++
**İş emri**, bir ya da birkaç kişiye verilen bir iştir: denetim, test, kalibrasyon ya da başka bir şey. IS-2026-0001 gibi numaralanır; açık durumdan yapılıyor durumuna geçer, kapanmadan önce onay bekler.

## Nasıl yapılır
1. **Ana iş süreçleri** grubundan **İş emirleri**'ni açın ve **Yeni iş emri**'ne basın. **Başlık**, **Tür**, **Son gün** ve **Kişi** verin, **Yeni iş emri**'ne basın. O kişiye zil üzerinden haber verilir.
2. İşin ekranında, işin verildiği kişi **Başla**'ya basar; iş bitince **Kapatılmasını iste**'ye basıp **Ne yapıldı**'yı yazar.
3. Sonra bir yönetici ya da sahip **Onayla ve kapat**'a basar ya da bir **Gerekçe** ile **Geri gönder**'e basar; işin kişilerine haber verilir.
4. **Bir kişiye daha ver** ve **Birini çıkar** işin kime verildiğini değiştirir; her kişiye haber verilir. **İşi iptal et** işi bir gerekçeyle durdurur.

## Bilmekte yarar var
- Kapatılmasını isteyen onaylayamaz: bir yönetici kendi işinin kapatılmasını istediğinde de başka bir yönetici ya da sahip onaylar.
- Son günü bugünden önce olup henüz kapanmamış bir iş listede **Gecikmiş** gösterilir ve ilk ekranda sayılır.
- Bir kişinin yapılacak işleri personel kartında görünür.
- İşin ekranında **Uygunsuzluk bağla**, **Olay bağla** ya da **Şikâyet bağla**, işin karşıladığı bir kalite kaydını adlandırır; kayıt işte listelenir.
- Kapanmış ya da iptal edilmiş bir iş olduğu gibi saklanır ve asla silinmez.
