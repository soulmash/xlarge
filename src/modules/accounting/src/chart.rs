//! The Turkish uniform chart (Tek Düzen Hesap Planı), as a template a
//! workspace loads.
//!
//! The communiqué lists every account as three digits: the chart's accounts,
//! under their groups. A further sub-account (`120.01`) is the workspace's
//! own; the communiqué does not prescribe one, so this template does not
//! invent one. Class 8 is empty and class 9 is whatever the business writes
//! for itself, so neither is here. Both cost options are here: 7/A and 7/B.
//!
//! Loading adds a code the workspace does not have. A name or a kind already
//! set stays, and so does an account the workspace added itself (spec 164).

use serde::Serialize;
use xlarge_platform::db::Handle;
use xlarge_platform::error::{AppError, Result};

/// The only template this build ships.
pub const TEMPLATE: &str = "tdhp";

/// How many accounts the template holds. The test names this number, so a
/// row dropped from the list below is a failure rather than a quieter chart.
pub const LEN: usize = 271;

/// `(code, name, kind)`. Names are the chart's own, which an accountant reads
/// as written. A contra account keeps the class's kind: `103` is still an
/// asset, as the chart this product already sowed it.
pub const TDHP: &[(&str, &str, &str)] = &[
    // 1 Dönen varlıklar
    ("100", "Kasa", "asset"),
    ("101", "Alınan Çekler", "asset"),
    ("102", "Bankalar", "asset"),
    ("103", "Verilen Çekler ve Ödeme Emirleri", "asset"),
    ("108", "Diğer Hazır Değerler", "asset"),
    ("110", "Hisse Senetleri", "asset"),
    ("111", "Özel Kesim Tahvil, Senet ve Bonoları", "asset"),
    ("112", "Kamu Kesimi Tahvil, Senet ve Bonoları", "asset"),
    ("118", "Diğer Menkul Kıymetler", "asset"),
    ("119", "Menkul Kıymetler Değer Düşüklüğü Karşılığı", "asset"),
    ("120", "Alıcılar", "asset"),
    ("121", "Alacak Senetleri", "asset"),
    ("122", "Alacak Senetleri Reeskontu", "asset"),
    (
        "124",
        "Kazanılmamış Finansal Kiralama Faiz Gelirleri",
        "asset",
    ),
    ("126", "Verilen Depozito ve Teminatlar", "asset"),
    ("127", "Diğer Ticari Alacaklar", "asset"),
    ("128", "Şüpheli Ticari Alacaklar", "asset"),
    ("129", "Şüpheli Ticari Alacaklar Karşılığı", "asset"),
    ("131", "Ortaklardan Alacaklar", "asset"),
    ("132", "İştiraklerden Alacaklar", "asset"),
    ("133", "Bağlı Ortaklıklardan Alacaklar", "asset"),
    ("135", "Personelden Alacaklar", "asset"),
    ("136", "Diğer Çeşitli Alacaklar", "asset"),
    ("137", "Diğer Alacak Senetleri Reeskontu", "asset"),
    ("138", "Şüpheli Diğer Alacaklar", "asset"),
    ("139", "Şüpheli Diğer Alacaklar Karşılığı", "asset"),
    ("150", "İlk Madde ve Malzeme", "asset"),
    ("151", "Yarı Mamuller - Üretim", "asset"),
    ("152", "Mamuller", "asset"),
    ("153", "Ticari Mallar", "asset"),
    ("157", "Diğer Stoklar", "asset"),
    ("158", "Stok Değer Düşüklüğü Karşılığı", "asset"),
    ("159", "Verilen Sipariş Avansları", "asset"),
    (
        "170",
        "Yıllara Yaygın İnşaat ve Onarım Maliyetleri",
        "asset",
    ),
    (
        "171",
        "Yıllara Yaygın İnşaat ve Onarım Maliyetleri",
        "asset",
    ),
    (
        "172",
        "Yıllara Yaygın İnşaat ve Onarım Maliyetleri",
        "asset",
    ),
    (
        "173",
        "Yıllara Yaygın İnşaat ve Onarım Maliyetleri",
        "asset",
    ),
    (
        "174",
        "Yıllara Yaygın İnşaat ve Onarım Maliyetleri",
        "asset",
    ),
    (
        "175",
        "Yıllara Yaygın İnşaat ve Onarım Maliyetleri",
        "asset",
    ),
    (
        "176",
        "Yıllara Yaygın İnşaat ve Onarım Maliyetleri",
        "asset",
    ),
    (
        "177",
        "Yıllara Yaygın İnşaat ve Onarım Maliyetleri",
        "asset",
    ),
    (
        "178",
        "Yıllara Yaygın İnşaat ve Onarım Maliyetleri",
        "asset",
    ),
    ("179", "Taşeronlara Verilen Avanslar", "asset"),
    ("180", "Gelecek Aylara Ait Giderler", "asset"),
    ("181", "Gelir Tahakkukları", "asset"),
    ("190", "Devreden KDV", "asset"),
    ("191", "İndirilecek KDV", "asset"),
    ("192", "Diğer KDV", "asset"),
    ("193", "Peşin Ödenen Vergiler ve Fonlar", "asset"),
    ("195", "İş Avansları", "asset"),
    ("196", "Personel Avansları", "asset"),
    ("197", "Sayım ve Tesellüm Noksanları", "asset"),
    ("198", "Diğer Çeşitli Dönen Varlıklar", "asset"),
    ("199", "Diğer Dönen Varlıklar Karşılığı", "asset"),
    // 2 Duran varlıklar
    ("220", "Alıcılar", "asset"),
    ("221", "Alacak Senetleri", "asset"),
    ("222", "Alacak Senetleri Reeskontu", "asset"),
    (
        "224",
        "Kazanılmamış Finansal Kiralama Faiz Gelirleri",
        "asset",
    ),
    ("226", "Verilen Depozito ve Teminatlar", "asset"),
    ("229", "Şüpheli Alacaklar Karşılığı", "asset"),
    ("231", "Ortaklardan Alacaklar", "asset"),
    ("232", "İştiraklerden Alacaklar", "asset"),
    ("233", "Bağlı Ortaklıklardan Alacaklar", "asset"),
    ("235", "Personelden Alacaklar", "asset"),
    ("236", "Diğer Çeşitli Alacaklar", "asset"),
    ("237", "Diğer Alacak Senetleri Reeskontu", "asset"),
    ("239", "Şüpheli Diğer Alacaklar Karşılığı", "asset"),
    ("240", "Bağlı Menkul Kıymetler", "asset"),
    (
        "241",
        "Bağlı Menkul Kıymetler Değer Düşüklüğü Karşılığı",
        "asset",
    ),
    ("242", "İştirakler", "asset"),
    ("243", "İştiraklere Sermaye Taahhütleri", "asset"),
    (
        "244",
        "İştirakler Sermaye Payları Değer Düşüklüğü Karşılığı",
        "asset",
    ),
    ("245", "Bağlı Ortaklıklar", "asset"),
    ("246", "Bağlı Ortaklıklara Sermaye Taahhütleri", "asset"),
    (
        "247",
        "Bağlı Ortaklıklar Sermaye Payları Değer Düşüklüğü Karşılığı",
        "asset",
    ),
    ("248", "Diğer Mali Duran Varlıklar", "asset"),
    ("249", "Diğer Mali Duran Varlıklar Karşılığı", "asset"),
    ("250", "Arazi ve Arsalar", "asset"),
    ("251", "Yeraltı ve Yerüstü Düzenleri", "asset"),
    ("252", "Binalar", "asset"),
    ("253", "Tesis, Makine ve Cihazlar", "asset"),
    ("254", "Taşıtlar", "asset"),
    ("255", "Demirbaşlar", "asset"),
    ("256", "Diğer Maddi Duran Varlıklar", "asset"),
    ("257", "Birikmiş Amortismanlar", "asset"),
    ("258", "Yapılmakta Olan Yatırımlar", "asset"),
    ("259", "Verilen Avanslar", "asset"),
    ("260", "Haklar", "asset"),
    ("261", "Şerefiye", "asset"),
    ("262", "Kuruluş ve Örgütlenme Giderleri", "asset"),
    ("263", "Araştırma ve Geliştirme Giderleri", "asset"),
    ("264", "Özel Maliyetler", "asset"),
    ("267", "Diğer Maddi Olmayan Duran Varlıklar", "asset"),
    ("268", "Birikmiş Amortismanlar", "asset"),
    ("269", "Verilen Avanslar", "asset"),
    ("271", "Arama Giderleri", "asset"),
    ("272", "Hazırlık ve Geliştirme Giderleri", "asset"),
    ("277", "Diğer Özel Tükenmeye Tabi Varlıklar", "asset"),
    ("278", "Birikmiş Tükenme Payları", "asset"),
    ("279", "Verilen Avanslar", "asset"),
    ("280", "Gelecek Yıllara Ait Giderler", "asset"),
    ("281", "Gelir Tahakkukları", "asset"),
    ("291", "Gelecek Yıllarda İndirilecek KDV", "asset"),
    ("292", "Diğer KDV", "asset"),
    ("293", "Gelecek Yıllar İhtiyacı Stoklar", "asset"),
    (
        "294",
        "Elden Çıkarılacak Stoklar ve Maddi Duran Varlıklar",
        "asset",
    ),
    ("295", "Peşin Ödenen Vergiler ve Fonlar", "asset"),
    ("297", "Diğer Çeşitli Duran Varlıklar", "asset"),
    ("298", "Stok Değer Düşüklüğü Karşılığı", "asset"),
    ("299", "Birikmiş Amortismanlar", "asset"),
    // 3 Kısa vadeli yabancı kaynaklar
    ("300", "Banka Kredileri", "liability"),
    (
        "303",
        "Uzun Vadeli Kredilerin Anapara Taksitleri ve Faizleri",
        "liability",
    ),
    (
        "304",
        "Tahvil Anapara Borç, Taksit ve Faizleri",
        "liability",
    ),
    ("305", "Çıkarılmış Bonolar ve Senetler", "liability"),
    ("306", "Çıkarılmış Diğer Menkul Kıymetler", "liability"),
    ("308", "Menkul Kıymetler İhraç Farkları", "liability"),
    ("309", "Diğer Mali Borçlar", "liability"),
    ("320", "Satıcılar", "liability"),
    ("321", "Borç Senetleri", "liability"),
    ("322", "Borç Senetleri Reeskontu", "liability"),
    ("326", "Alınan Depozito ve Teminatlar", "liability"),
    ("329", "Diğer Ticari Borçlar", "liability"),
    ("331", "Ortaklara Borçlar", "liability"),
    ("332", "İştiraklere Borçlar", "liability"),
    ("333", "Bağlı Ortaklıklara Borçlar", "liability"),
    ("335", "Personele Borçlar", "liability"),
    ("336", "Diğer Çeşitli Borçlar", "liability"),
    ("337", "Diğer Borç Senetleri Reeskontu", "liability"),
    ("340", "Alınan Sipariş Avansları", "liability"),
    ("349", "Alınan Diğer Avanslar", "liability"),
    ("360", "Ödenecek Vergi ve Fonlar", "liability"),
    ("361", "Ödenecek Sosyal Güvenlik Kesintileri", "liability"),
    (
        "368",
        "Vadesi Geçmiş, Ertelenmiş veya Taksitlendirilmiş Vergi ve Diğer Yükümlülükler",
        "liability",
    ),
    ("369", "Ödenecek Diğer Yükümlülükler", "liability"),
    (
        "370",
        "Dönem Kârı Vergi ve Diğer Yasal Yükümlülük Karşılıkları",
        "liability",
    ),
    (
        "371",
        "Dönem Kârının Peşin Ödenen Vergi ve Diğer Yükümlülükleri",
        "liability",
    ),
    ("372", "Kıdem Tazminatı Karşılığı", "liability"),
    ("373", "Maliyet Giderleri Karşılığı", "liability"),
    ("379", "Diğer Borç ve Gider Karşılıkları", "liability"),
    ("380", "Gelecek Aylara Ait Gelirler", "liability"),
    ("381", "Gider Tahakkukları", "liability"),
    ("391", "Hesaplanan KDV", "liability"),
    ("392", "Diğer KDV", "liability"),
    ("393", "Merkez ve Şubeler Cari Hesabı", "liability"),
    ("397", "Sayım ve Tesellüm Fazlaları", "liability"),
    ("399", "Diğer Çeşitli Yabancı Kaynaklar", "liability"),
    // 4 Uzun vadeli yabancı kaynaklar
    ("400", "Banka Kredileri", "liability"),
    ("405", "Çıkarılmış Tahviller", "liability"),
    ("407", "Çıkarılmış Diğer Menkul Kıymetler", "liability"),
    ("408", "Menkul Kıymetler İhraç Farkları", "liability"),
    ("409", "Diğer Mali Borçlar", "liability"),
    ("420", "Satıcılar", "liability"),
    ("421", "Borç Senetleri", "liability"),
    ("422", "Borç Senetleri Reeskontu", "liability"),
    ("426", "Alınan Depozito ve Teminatlar", "liability"),
    ("429", "Diğer Ticari Borçlar", "liability"),
    ("431", "Ortaklara Borçlar", "liability"),
    ("432", "İştiraklere Borçlar", "liability"),
    ("433", "Bağlı Ortaklıklara Borçlar", "liability"),
    ("436", "Diğer Çeşitli Borçlar", "liability"),
    ("437", "Diğer Borç Senetleri Reeskontu", "liability"),
    (
        "438",
        "Kamuya Olan Ertelenmiş veya Taksitlendirilmiş Borçlar",
        "liability",
    ),
    ("440", "Alınan Sipariş Avansları", "liability"),
    ("449", "Alınan Diğer Avanslar", "liability"),
    ("472", "Kıdem Tazminatı Karşılığı", "liability"),
    ("479", "Diğer Borç ve Gider Karşılıkları", "liability"),
    ("480", "Gelecek Yıllara Ait Gelirler", "liability"),
    ("481", "Gider Tahakkukları", "liability"),
    (
        "492",
        "Gelecek Yıllara Ertelenen veya Terkin Edilecek KDV",
        "liability",
    ),
    ("493", "Tesise Katılma Payları", "liability"),
    (
        "499",
        "Diğer Çeşitli Uzun Vadeli Yabancı Kaynaklar",
        "liability",
    ),
    // 5 Özkaynaklar
    ("500", "Sermaye", "equity"),
    ("501", "Ödenmemiş Sermaye", "equity"),
    ("502", "Sermaye Düzeltmesi Olumlu Farkları", "equity"),
    ("503", "Sermaye Düzeltmesi Olumsuz Farkları", "equity"),
    ("520", "Hisse Senedi İhraç Primleri", "equity"),
    ("521", "Hisse Senedi İptal Kârları", "equity"),
    (
        "522",
        "Maddi Duran Varlık Yeniden Değerleme Artışları",
        "equity",
    ),
    ("523", "İştirakler Yeniden Değerleme Artışları", "equity"),
    ("529", "Diğer Sermaye Yedekleri", "equity"),
    ("540", "Yasal Yedekler", "equity"),
    ("541", "Statü Yedekleri", "equity"),
    ("542", "Olağanüstü Yedekler", "equity"),
    ("548", "Diğer Kâr Yedekleri", "equity"),
    ("549", "Özel Fonlar", "equity"),
    ("570", "Geçmiş Yıllar Kârları", "equity"),
    ("580", "Geçmiş Yıllar Zararları", "equity"),
    ("590", "Dönem Net Kârı", "equity"),
    ("591", "Dönem Net Zararı", "equity"),
    // 6 Gelir tablosu. A return sits on an income account, as 610 already did,
    // so a debit reduces income. A cost sits on an expense account.
    ("600", "Yurt İçi Satışlar", "income"),
    ("601", "Yurt Dışı Satışlar", "income"),
    ("602", "Diğer Gelirler", "income"),
    ("610", "Satıştan İadeler", "income"),
    ("611", "Satış İskontoları", "income"),
    ("612", "Diğer İndirimler", "income"),
    ("620", "Satılan Mamuller Maliyeti", "expense"),
    ("621", "Satılan Ticari Mallar Maliyeti", "expense"),
    ("622", "Satılan Hizmet Maliyeti", "expense"),
    ("623", "Diğer Satışların Maliyeti", "expense"),
    ("630", "Araştırma ve Geliştirme Giderleri", "expense"),
    ("631", "Pazarlama, Satış ve Dağıtım Giderleri", "expense"),
    ("632", "Genel Yönetim Giderleri", "expense"),
    ("640", "İştiraklerden Temettü Gelirleri", "income"),
    ("641", "Bağlı Ortaklıklardan Temettü Gelirleri", "income"),
    ("642", "Faiz Gelirleri", "income"),
    ("643", "Komisyon Gelirleri", "income"),
    ("644", "Konusu Kalmayan Karşılıklar", "income"),
    ("645", "Menkul Kıymet Satış Kârları", "income"),
    ("646", "Kambiyo Kârları", "income"),
    ("647", "Reeskont Faiz Gelirleri", "income"),
    ("648", "Enflasyon Düzeltmesi Kârları", "income"),
    ("649", "Diğer Olağan Gelir ve Kârlar", "income"),
    ("653", "Komisyon Giderleri", "expense"),
    ("654", "Karşılık Giderleri", "expense"),
    ("655", "Menkul Kıymet Satış Zararları", "expense"),
    ("656", "Kambiyo Zararları", "expense"),
    ("657", "Reeskont Faiz Giderleri", "expense"),
    ("658", "Enflasyon Düzeltmesi Zararları", "expense"),
    ("659", "Diğer Olağan Gider ve Zararlar", "expense"),
    ("660", "Kısa Vadeli Borçlanma Giderleri", "expense"),
    ("661", "Uzun Vadeli Borçlanma Giderleri", "expense"),
    ("671", "Önceki Dönem Gelir ve Kârları", "income"),
    ("679", "Diğer Olağandışı Gelir ve Kârlar", "income"),
    ("680", "Çalışmayan Kısım Gider ve Zararları", "expense"),
    ("681", "Önceki Dönem Gider ve Zararları", "expense"),
    ("689", "Diğer Olağandışı Gider ve Zararlar", "expense"),
    ("690", "Dönem Kârı veya Zararı", "income"),
    (
        "691",
        "Dönem Kârı Vergi ve Diğer Yasal Yükümlülük Karşılıkları",
        "expense",
    ),
    ("692", "Dönem Net Kârı veya Zararı", "income"),
    (
        "697",
        "Yıllara Yaygın İnşaat Enflasyon Düzeltme Hesabı",
        "income",
    ),
    ("698", "Enflasyon Düzeltme Hesabı", "income"),
    // 7 Maliyet hesapları, 7/A and 7/B.
    ("700", "Maliyet Muhasebesi Bağlantı Hesabı", "expense"),
    ("701", "Maliyet Muhasebesi Yansıtma Hesabı", "expense"),
    ("710", "Direkt İlk Madde ve Malzeme Giderleri", "expense"),
    (
        "711",
        "Direkt İlk Madde ve Malzeme Yansıtma Hesabı",
        "expense",
    ),
    ("712", "Direkt İlk Madde ve Malzeme Fiyat Farkı", "expense"),
    ("713", "Direkt İlk Madde ve Malzeme Miktar Farkı", "expense"),
    ("720", "Direkt İşçilik Giderleri", "expense"),
    ("721", "Direkt İşçilik Giderleri Yansıtma Hesabı", "expense"),
    ("722", "Direkt İşçilik Ücret Farkları", "expense"),
    ("723", "Direkt İşçilik Süre (Zaman) Farkları", "expense"),
    ("730", "Genel Üretim Giderleri", "expense"),
    ("731", "Genel Üretim Giderleri Yansıtma Hesabı", "expense"),
    ("732", "Genel Üretim Giderleri Bütçe Farkları", "expense"),
    (
        "733",
        "Genel Üretim Giderleri Verimlilik Farkları",
        "expense",
    ),
    ("734", "Genel Üretim Giderleri Kapasite Farkları", "expense"),
    ("740", "Hizmet Üretim Maliyeti", "expense"),
    ("741", "Hizmet Üretim Maliyeti Yansıtma Hesabı", "expense"),
    ("742", "Hizmet Üretim Maliyeti Fark Hesapları", "expense"),
    ("750", "Araştırma ve Geliştirme Giderleri", "expense"),
    (
        "751",
        "Araştırma ve Geliştirme Giderleri Yansıtma Hesabı",
        "expense",
    ),
    ("752", "Araştırma ve Geliştirme Gider Farkları", "expense"),
    ("760", "Pazarlama Satış ve Dağıtım Giderleri", "expense"),
    (
        "761",
        "Pazarlama Satış ve Dağıtım Giderleri Yansıtma Hesabı",
        "expense",
    ),
    (
        "762",
        "Pazarlama Satış ve Dağıtım Giderleri Fark Hesabı",
        "expense",
    ),
    ("770", "Genel Yönetim Giderleri", "expense"),
    ("771", "Genel Yönetim Giderleri Yansıtma Hesabı", "expense"),
    ("772", "Genel Yönetim Gider Farkları", "expense"),
    ("780", "Finansman Giderleri", "expense"),
    ("781", "Finansman Giderleri Yansıtma Hesabı", "expense"),
    ("782", "Finansman Giderleri Fark Hesabı", "expense"),
    ("790", "İlk Madde ve Malzeme Giderleri", "expense"),
    ("791", "İşçi Ücret ve Giderleri", "expense"),
    ("792", "Memur Ücret ve Giderleri", "expense"),
    ("793", "Dışarıdan Sağlanan Fayda ve Hizmetler", "expense"),
    ("794", "Çeşitli Giderler", "expense"),
    ("795", "Vergi, Resim ve Harçlar", "expense"),
    ("796", "Amortisman ve Tükenme Payları", "expense"),
    ("797", "Finansman Giderleri", "expense"),
    ("798", "Gider Çeşitleri Yansıtma Hesabı", "expense"),
    ("799", "Üretim Maliyet Hesabı", "expense"),
];

/// What a load answers: which template, how many accounts it added, and how
/// many the template holds.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loaded {
    pub template: String,
    pub added: usize,
    pub total: usize,
}

/// What a load is asked with. No template means the uniform chart.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartRequest {
    #[serde(default)]
    pub template: Option<String>,
}

/// The template a load names. Blank is the uniform chart.
pub fn resolve(template: Option<&str>) -> Result<&'static str> {
    match template.map(str::trim).filter(|key| !key.is_empty()) {
        None => Ok(TEMPLATE),
        Some(TEMPLATE) => Ok(TEMPLATE),
        Some(_) => Err(AppError::new("accounting.no_such_chart").on_field("template")),
    }
}

/// Add every account of the template that the workspace does not have.
///
/// A code already there is left as it is: its name, its kind, and whether it
/// is archived. An account the workspace opened itself, such as `120.01`, is
/// not in the template and is not touched.
pub async fn load(handle: &Handle, template: &str) -> Result<Loaded> {
    let key = resolve(Some(template))?;
    let mut response = handle
        .conn()
        .query("SELECT VALUE code FROM account")
        .await
        .map_err(AppError::from)?;
    let have: Vec<String> = response.take(0).map_err(AppError::from)?;
    let missing: Vec<serde_json::Value> = TDHP
        .iter()
        .filter(|row| !have.iter().any(|code| code == row.0))
        .map(|row| serde_json::json!({ "code": row.0, "name": row.1, "kind": row.2 }))
        .collect();
    let added = missing.len();
    if added > 0 {
        handle
            .guarded(
                "FOR $row IN $rows {
                     CREATE account SET code = $row.code, name = $row.name, kind = $row.kind;
                 };",
            )
            .bind("rows", missing)
            .run()
            .await?;
    }
    Ok(Loaded {
        template: key.to_string(),
        added,
        total: TDHP.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The twenty-eight accounts this product already sowed, with the names
    /// and kinds a workspace that has them must keep seeing.
    const KEPT: &[(&str, &str, &str)] = &[
        ("100", "Kasa", "asset"),
        ("101", "Alınan Çekler", "asset"),
        ("102", "Bankalar", "asset"),
        ("103", "Verilen Çekler ve Ödeme Emirleri", "asset"),
        ("108", "Diğer Hazır Değerler", "asset"),
        ("120", "Alıcılar", "asset"),
        ("153", "Ticari Mallar", "asset"),
        ("191", "İndirilecek KDV", "asset"),
        ("197", "Sayım ve Tesellüm Noksanları", "asset"),
        ("253", "Tesis, Makine ve Cihazlar", "asset"),
        ("254", "Taşıtlar", "asset"),
        ("255", "Demirbaşlar", "asset"),
        ("257", "Birikmiş Amortismanlar", "asset"),
        ("320", "Satıcılar", "liability"),
        ("335", "Personele Borçlar", "liability"),
        ("360", "Ödenecek Vergi ve Fonlar", "liability"),
        ("361", "Ödenecek Sosyal Güvenlik Kesintileri", "liability"),
        ("373", "Maliyet Giderleri Karşılığı", "liability"),
        ("391", "Hesaplanan KDV", "liability"),
        ("397", "Sayım ve Tesellüm Fazlaları", "liability"),
        ("500", "Sermaye", "equity"),
        ("600", "Yurt İçi Satışlar", "income"),
        ("601", "Yurt Dışı Satışlar", "income"),
        ("610", "Satıştan İadeler", "income"),
        ("621", "Satılan Ticari Mallar Maliyeti", "expense"),
        ("689", "Diğer Olağandışı Gider ve Zararlar", "expense"),
        ("720", "Direkt İşçilik Giderleri", "expense"),
        ("770", "Genel Yönetim Giderleri", "expense"),
    ];

    fn shaped(code: &str) -> bool {
        let mut parts = code.split('.');
        let Some(head) = parts.next() else {
            return false;
        };
        head.len() == 3
            && head.chars().all(|c| c.is_ascii_digit())
            && parts.all(|part| {
                (1..=6).contains(&part.len())
                    && part
                        .chars()
                        .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
            })
    }

    /// The class says the kind, except the income statement, which splits
    /// income from expense the way `610` and `621` already did.
    fn kind_of(code: &str) -> &'static str {
        match code.as_bytes()[0] {
            b'1' | b'2' => "asset",
            b'3' | b'4' => "liability",
            b'5' => "equity",
            b'7' => "expense",
            b'6' => match &code[..2] {
                "60" | "61" | "64" | "67" => "income",
                "62" | "63" | "65" | "66" | "68" => "expense",
                "69" => {
                    if code == "691" {
                        "expense"
                    } else {
                        "income"
                    }
                }
                _ => panic!("{code}"),
            },
            _ => panic!("{code}"),
        }
    }

    #[test]
    fn the_uniform_chart_lists_every_official_account_once() {
        assert_eq!(TDHP.len(), LEN);
        assert_eq!(KEPT.len(), 28);
        let mut seen = std::collections::BTreeSet::new();
        for (code, name, kind) in TDHP {
            assert!(shaped(code), "{code}");
            assert!(!name.trim().is_empty(), "{code}");
            assert_eq!(*kind, kind_of(code), "{code}");
            assert!(seen.insert(*code), "twice: {code}");
        }
        for (code, name, kind) in KEPT {
            let found = TDHP.iter().find(|row| row.0 == *code).copied();
            assert_eq!(found, Some((*code, *name, *kind)), "{code}");
        }
        // Gaps the communiqué leaves empty, and the classes it does not list.
        for absent in [
            "104", "123", "194", "265", "301", "650", "693", "800", "900",
        ] {
            assert!(
                !seen.contains(absent),
                "{absent} is not an official account"
            );
        }
        for present in [
            "100", "119", "159", "179", "199", "249", "259", "269", "279", "299", "309", "399",
            "409", "499", "503", "549", "591", "602", "612", "632", "649", "659", "661", "679",
            "692", "698", "701", "734", "799",
        ] {
            assert!(seen.contains(present), "{present}");
        }
    }

    #[test]
    fn a_blank_template_is_the_uniform_chart_and_another_is_refused() {
        assert_eq!(resolve(None).expect("the chart"), TEMPLATE);
        assert_eq!(resolve(Some("  ")).expect("the chart"), TEMPLATE);
        assert_eq!(resolve(Some("tdhp")).expect("the chart"), TEMPLATE);
        let err = resolve(Some("other")).expect_err("no such chart");
        assert_eq!(err.code, "accounting.no_such_chart");
    }
}
