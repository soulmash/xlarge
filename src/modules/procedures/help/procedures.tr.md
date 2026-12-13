+++
id = "procedures.procedures"
module = "procedures"
lang = "tr"
title = "Prosedürler"
screens = ["procedures.procedures", "procedures.procedure", "procedures.executions", "procedures.execution"]
asks = ["prosedür açmak", "yürütmeyi kim onaylayabilir", "bir kontrol değiştirilebilir mi"]
+++
Bir **prosedür**, her birinin bir kontrolü olan numaralı adımlardır. Bir **yürütme**, etkin bir sürümün bir kez çalışmasıdır.

## Nasıl yapılır
1. **Prosedür aç** düğmesine basın. Her adımı `talimat | kontrol` olarak, satır başına bir tane yazın.
2. Açın ve **Etkinleştir** düğmesine basın. Etkin bir prosedür yeni adım almaz. **Yeni sürüm** sonraki sürümü taslak açar ve adımları kopyalar.
3. **Başlat** düğmesine basın. Her kontrolü yazın, sonra **Tamamla** düğmesine basın.
4. Başka biri **İncele** düğmesine, sonra **Onayla** düğmesine basar.

## Bilmekte yarar var
- Yürütmeyi yapan kişi onu inceleyemez ve onaylayamaz.
- Yazılmış bir kontrol durur. Yeniden yazılmaz ve adım silinmez.
- Bir yürütme, başladığı sürümü kopyalar. Sonraki bir sürüm onu değiştirmez.
