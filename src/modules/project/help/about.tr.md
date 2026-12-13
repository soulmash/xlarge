+++
id = "project.about"
module = "project"
lang = "tr"
title = "Projeler, görevler ve saatler"
screens = ["project.projects", "project.project", "project.task", "project.line", "project.timesheet"]
asks = ["Bir müşteri için proje nasıl açılır?", "Bir göreve saatimi nasıl yazarım?", "Projenin saatleri nasıl faturalanır?", "Projemi neden kapatamıyorum?"]
+++
Proje bir müşteri için yapılan iştir: görevleri, insanların bu görevlere harcadığı saatler ve işin nerede durduğu. Henüz faturalanmamış saatler, projenin saat ücretiyle taslak bir satış siparişine dönüşür.

## Proje açmak
1. Menüde **Ana iş süreçleri** altında **Projeler**'i açın.
2. **Yeni proje**'ye tıklayın, bir **Ad** verin; varsa **Müşteri** ve **Bitiş tarihi**'ni seçin.
3. Projenin ekranında, kartındaki bir değere tıklayarak düzeltin: yöneticisi, **Saat ücreti** ve saatlerinin faturalandığı **Hizmet**.

## Panodaki görevler
1. **Görev ekle**'ye tıklayın, adını yazın ve kimin yapacağını biliyorsanız ona verin. Zilinden haber alır.
2. Pano **Yapılacak**, **Yapılıyor** ve **Bitti** sütunlarını yan yana gösterir; telefonda alt alta.
3. Bir göreve tıklayarak açın. İleri ya da geri almak için **Durum**'una, düzeltmek için başka bir değerine tıklayın.

## Saat yazmak
1. **Zaman çizelgem**'i açıp **Saat yaz**'a tıklayın ya da görevi açıp orada **Saat yaz**'a tıklayın.
2. **Saat**'i çeyrek saatlerle yazın (1,5 bir buçuk saattir); bugün değilse **Gün**'ü ve ne yapıldığını bir satırla yazın.
3. Bir gündeki saatleriniz 24'ü geçemez. Bir satır, ona tıklanarak düzeltilir: yazan aynı gün, sonrasında yönetici ya da sahip.

## Bilmekte yarar var
- **Nerede duruyor**, kaç görevin bittiğini, her kişi için planlanan ve yazılan saatleri ve süresi geçmiş görevleri gösterir.
- **Saatleri faturala**, bir güne kadar faturalanmamış saatleri görev başına bir satırla tek bir taslak satış siparişine çevirir. Faturalanmış saat artık düzeltilemez. O sipariş iptal edilirse saatleri yeniden faturalanabilir.
- Bir hizmet satırının açtığı projenin saatleri başkadır: her zaman çizelgesi satırı, o satış satırının fiyatıyla taslak faturanın kendi satırı olur ve yalnız bir kez. Proje, bu saatlerin maliyetini faturalanan tutarla yan yana gösterir.
- **Yapılıyor**'da görev varken proje kapatılamaz; kapalı projeye yeni görev ya da saat yazılmaz.
- Taslak bir satış siparişindeki hizmet satırı, proje açmak üzere işaretlenebilir. Sipariş onaylanınca o satır bir proje ve bir görev açar; her biri diğerini kaydeder. Başka bir satır bir şey açmaz.
- Bir görev, aynı projenin başka bir görevini bekleyebilir. Beklediği görev açıkken bitti işaretlenemez ve bekleme daire olamaz.
- Kilometre taşı, projenin adlandırılmış bir günüdür. Ondan fatura kesilmez.
- Bir görev bir güne kadar her gün, her hafta ya da her ay yinelenebilir. Bitti işaretlenince bir sonrakisi açılır.
- Şablon, adlandırılmış bir görev listesidir. Uygulanınca projeyi o görevlerle doldurur; alt görev en fazla bir düzeydir.
- Müşterisi yazılı bir proje portalda paylaşılabilir. Müşteri görevleri ve kaçının bittiğini okur; ücreti ve saatleri okumaz.
