+++
id = "service.about"
module = "service"
lang = "tr"
title = "Müşterinin yerinde servis işleri"
screens = ["service.jobs", "service.job", "service.days", "service.today"]
asks = ["Servis ziyareti nasıl planlanır?", "Teknisyen bir işi nasıl tamamlar?", "Bir işin parçaları nereden düşer?", "Servis işi nasıl faturalanır?"]
+++
Servis işi müşterinin yerinde yapılan iştir: bir zamana planlanır, bir teknisyene verilir, kullandığı parçalar ve çalıştığı saatler yazılır, bir kez notla tamamlanır ve bir kez faturalanır.

## İş planlamak
1. Menüde **Ticari** altında **Servis işleri**'ni açın ve **İş planla**'ya tıklayın.
2. **Müşteri**'yi, **Planlanan zaman**'ı ve **Teknisyen**'i seçin, **Yapılacak iş**'i yazın. Başka bir adres yazmazsanız müşterinin adresi kullanılır.
3. Teknisyen zilinden haber alır. **Yeniden planla** işe başka bir zaman ya da başka bir teknisyen verir; ikisine de haber gider.

## İşi yapmak
1. Teknisyen **Ana iş süreçleri** altında **Bugünkü işlerim**'i açar, işi açar ve **Başla**'ya tıklar.
2. **Parça ekle** ile ürün kodunu ve miktarı yazın; liste fiyatıyla fiyatlanır. Garantideki parça için **Müşteriye yansıtılır** işaretini kaldırın.
3. **İşçilik ekle** ile yapılan işi, çeyrek saatlerle saati ve saat ücretini yazın.
4. Ne yapıldığını bir notla yazıp **Tamamla**'ya tıklayın. Parçalar işin stoktaki yerinden, örneğin teknisyenin aracından düşer ve iş kalıcı olarak biter.

## Bilmekte yarar var
- Araçta olmayan bir parça tamamlamayı reddettirir ve raftan hiçbir şey düşmez.
- Muhasebeye her parçanın maliyeti bildirilir: yansıtılan satılanın maliyeti, garantideki işletmenin kendi gideri olarak.
- **Faturayı oluştur**, bitmiş bir işin yansıtılan satırlarını müşteri için bir fatura taslağına bir kez çevirir.
- **Teknisyenlerin günleri**, her teknisyenin önümüzdeki haftadaki açık işlerini gösterir.
