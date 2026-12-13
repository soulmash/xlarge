+++
id = "expense.about"
module = "expense"
lang = "tr"
title = "Masraflar: fişleriyle beyanlar, bir başkası onaylar, ödenir"
screens = ["expense.list", "expense.review", "expense.claim", "expense.line", "expense.categories", "expense.category"]
asks = ["taksi ve otel masrafımı beyan etmek", "kendi beyanımı neden onaylayamıyorum", "fişi benim yerime oku", "masraf hangi hesaba gider"]
+++
**Masraf beyanı**, bir ayda işletme için kendi cebinizden ödediklerinizi geri istemenizdir: her masraf bir gün, bir tür, KDV'siyle ödenen tutar, bir not ve fiştir. Her şirket kendi serisinden MSR-2026-0001 gibi numaralar; beyan taslaktan onay beklemeye, sonra onaylandıya, sonra ödendiye geçer.

## Nasıl yapılır
1. **Hesap** grubundan **Masraflarım**'ı açın ve **Yeni beyan**'a basın. **Ne için** ve **Ay** yazın, **Yeni beyan**'a basın.
2. Beyanın ekranında **Masraf ekle**'ye basın: **Gün**, **Tür**, KDV dahil **Ödenen tutar**, **KDV** oranı, **Not** ve **Fiş**'in fotoğrafı ya da PDF'i. Kaç masraf varsa ekleyin.
3. Çalışma alanında bir asistan varsa **Fiş oku**, fişin fotoğrafını alır ve masrafı sizin yerinize yazar: bulduğu gün, tutar ve KDV, **Fişten okundu** işaretiyle. Açıp kontrol edin; bir şeyi değiştirince işaret kalkar.
4. **Gönder**'e basın. Bundan sonra masrafları değişmez ve yöneticilere haber verilir.
5. Bir yönetici ya da sahip **Ticari** gruptan **Masraf beyanları**'nı açar, beyanı açar ve **Onayla**'ya basar ya da **Neden** yazarak **Geri gönder**'e basar. Geri gönderilen beyan yeniden taslaktır: düzeltip yeniden gönderin.
6. Para ödenince **Ödendi olarak kaydet**'e basar ve ödendiği hesabı yazar: kasa için 100, banka için 102.

## Bilmekte yarar var
- Kimse kendi beyanını onaylayamaz; yönetici ya da sahip de olsa onayı bir başkası verir.
- Onaylanınca her türün masrafları kendi hesabına (sahip **Masraf türleri**'nde başka demedikçe 770), KDV 191'e, size borç 335'e gider. Ödenince 335, ödendiği hesaba karşı kapanır. Kayıtlar yevmiyeye gecenin muhasebeleştirmesiyle geçer.
- Buradan para ödenmez: **Ödendi olarak kaydet**, işletmenin bankadan ya da nakit ödediğini söyler.
- Bir beyan hiç silinmez, ödenmiş olan olduğu gibi kalır. Bir masrafın notu sizindir; hesabınız silinirse onunla gider.
- Bir yönetici, onaylanmış ya da ödenmiş bir beyanı müşteriye yeniden faturalar. Her masraf, o müşterinin açık satış siparişine (onaylı ve henüz faturalanmamış) bir satır olur. Birden çok açık sipariş varsa hangisi seçilir. Açık sipariş yoksa satırlar yeni bir taslak faturaya yazılır. Satırın tutarı masrafın KDV'siz halidir ve KDV'si türün yeniden fatura ürününündür. Önce türde **Yeniden fatura ürünü**'nü seçin. KDV, satış satırında yine değiştirilebilir. İkinci tıklama bir şey daha yazmaz.
