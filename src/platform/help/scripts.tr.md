+++
id = "scripts.about"
module = "scripts"
lang = "tr"
title = "Kendi betikleriniz"
screens = ["scripts.list", "scripts.script"]
asks = ["bir mal kabulünde küçük bir program çalıştır", "bir betiği onayla", "bir betik neyi çağırabilir"]
+++
Bir **betik** sizin yazdığınız küçük bir programdır, Rhai dilinde. Sunucunun içinde, sıkı sınırlarla çalışır ve yalnızca verdiğiniz eylemleri **çağırabilir**. Her yazı zincire betik olarak düşer, sizin adınıza değil.

## Nasıl yapılır
1. **Sistem** grubunda **Betikler**i açın ve **Yeni betik**e basın. Metni ve çağırabileceği eylemleri, virgülle yazın.
2. Taslağı okuyun. **Onaylayın**. Bunu yalnız sahip yapar, ve yalnızca o metni.
3. Elinizle **Çalıştırın**, ya da `stock.received` gibi bir olaya bağlayın.

## İyi bilin
- Taslak çalışmaz. Onaylı bir betiği değiştirmek yeni bir taslak açar; onaylı metin, yenisini onaylayana kadar çalışır.
- Betikler `XLARGE_SCRIPTS=on` ile açılana kadar kapalıdır.
- Bir betik dosya açamaz, ağa çıkamaz, saati okuyamaz, rastgele sayı çekemez.
