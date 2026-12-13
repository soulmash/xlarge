+++
id = "stats.studies"
module = "stats"
lang = "tr"
title = "Ölçüm, yeterlilik ve deneyler"
screens = ["stats.studies", "stats.msa", "stats.capabilities", "stats.capability", "stats.experiments", "stats.experiment"]
asks = ["ölçüm çalışması açmak", "yeterlilik göstergesini okumak", "bir faktöriyelin etkilerini okumak"]
+++
Bir **ölçüm çalışması** aynı parçaları, aynı operatörlerle, birden çok kez ölçer. Bir **yeterlilik çalışması** bir özelliği sınırlarıyla karşılaştırır. Bir **deney** tam faktöriyeldir: faktörlerin her kombinasyonu, aynı sayıda.

## Nasıl yapılır
1. **Çalışma aç** düğmesine basın. Her satıra bir okuma yazın: operatör, parça, tekrar, değer. Örneğin `A, 1, 1, 0.29`.
2. Çalışmayı açın. %GRR değerini ve ayrı kategori sayısını okuyun. 10'un altı kabul, 30'a kadar koşullu, üstü kabul edilmez.
3. Yeterlilik için sınırları yazın ve her satıra bir değer. Cp, Cpk, Pp, Ppk ve histogramı okuyun.
4. Deney için faktörleri yazın, örneğin `A, B, C`, ve her satıra bir koşu: yanıt, sonra her faktör için −1 ya da 1. Ortalamayı ve etkileri okuyun.

## Bilmekte yarar var
- Rakamlar çalışmayı açtığınızda hesaplanır. Saklanmaz.
- Bir deneyin koşuları açılışta bir kez sıraya konur ve o sıra kalır.
- Buradaki bir faktöriyel tam 2^k'dir, iki faktörden altıya kadar. Eksik bir kombinasyon reddedilir.
