+++
id = "loyalty.about"
module = "loyalty"
lang = "tr"
title = "Sadakat nasıl işler"
screens = ["loyalty.programs", "loyalty.cards", "loyalty.codes"]
asks = ["müşteri puanı nasıl kazanır", "hediye kartı nasıl verilir", "kod nerede kullanılır"]
+++
Bir sadakat programı müşteriye ne verileceğini söyler: her kuruş için puan, alınan miktara karşılık bedava miktar, yüzde indirim, hediye kartı veya e-cüzdan bakiyesi.

Müşteri katılınca **Sadakat kartları** ekranından kart ver. Puan kartı müşteriyi izler ve onaylanan her siparişte, tamamlanan her kasa satışında kazanır. Hediye kartı veya e-cüzdan tam kuruşla yüklenir ve kasada öder.

Kampanya başlarken **Sadakat kodları** ekranından kod ver. Bir kez denilen kod bir kez harcanır: iki kasa aynı anda bassa bile veritabanı ikinci kullanımı reddeder.

Kodu teklifte, siparişte veya kasa satışında `loyalty.apply` ile sun. İndirimi belgenin kendi modülü yazar, kartın geçmişi ne olduğunu tutar.
