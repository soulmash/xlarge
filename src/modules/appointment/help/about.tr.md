+++
id = "appointment.about"
module = "appointment"
lang = "tr"
title = "Randevular: türler, saatler ve alınan randevular"
screens = ["appointment.list", "appointment.appointment", "appointment.types", "appointment.type", "appointment.portal_appointments", "appointment.portal_book", "appointment.portal_slot"]
asks = ["bir müşteri için randevu al", "müşterilerin internetten randevu almasına izin ver", "müşteri gelmedi", "saat onda kaç yer boş"]
+++
**Randevu türü**, numune teslimi gibi bir ziyaret çeşididir: kaç **Dakika**, **Aynı anda kaç kişi**, **Günler** ve saatler. Saatleri, süresine bölünerek randevu saatleri olur.

## Nasıl yapılır
1. **Randevu türleri** altında **Yeni tür**'e basın: **Ad**, **Dakika**, **Aynı anda kaç kişi**, **Günler** (1-5 pazartesiden cumaya; boş bırakırsanız iş günleri), **Başlangıç saati** ve **Bitiş saati**.
2. **Ticari** grubunda **Randevular**'ı açıp **Yeni randevu**'ya basın: **Tür**, **Müşteri**, **Başlangıç** (türün saatlerinden biri) ve **Karşılayan**.
3. Randevuda: **Yapıldı**, **Gelmedi** ya da **İptal et**; iptal edilen yerini boşaltır.

## Müşterinin kendisi randevu alması
- Bir türde **Müşteri kendisi alabilir**'i işaretleyin; sahip **Müşteriler portaldan randevu alır**'ı açar.
- Bağlantısını izleyen müşteri o zaman **Randevu al** altında önümüzdeki iki haftanın boş saatlerini görür, birini alır ve **Randevularım** altında görür; sahibin belirlediği saate kadar (değiştirilmezse 24) iptal edebilir.
- Müşteri yalnız kendi randevularını görür; kimin karşılayacağını ya da personelin notunu hiç görmez.
