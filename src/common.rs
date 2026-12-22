//! Which language a short text is in, by its most common letters.
//!
//! A subject of a few words is too short to be told by which bytes follow each other: nearly every Chinese one is
//! also something in Korean. But only in its own set is it made of letters that people use every day.

use encoding_rs::Encoding;

/// The most common letters of Chinese as it is written in the People's Republic, with those of letters about trade.
const SIMPLIFIED: &str = "的一是不了在人有我他这个们中来上大为和国地到以说时要就出会可也你对生能而子那得于着下自之年过发后作里用道行所然家种事成方多经么去法学如都同现当没动面起看定天分还进好小部其些主样理心她本前开但因只从想实日军者意无力它与长把机十民第公此已工使情明性知全三又关点正业外将两高间由问很最重并物手应战向头文体政美相见被利什二等产或新己制身果加西斯月话合回特代内信表化老给世位次度门任常先海通教儿原东声提立及比员解水名真论处走义各入几口认条平系气题活尔更别打女变四神总何电数安少报才结反受目太量再感建务做接必场件计管期市直德资命山金指克许统区保至队形社便空决治展马科司五基眼书非则听白却界达光放强即像难且权思王象完设式色路记南品住告类求据程北边死张该交规万取拉格望觉术领共确传师观清今切院让识候带导争运您请谢订单货附件发票客户价格号码收到邮回复好吗需联系合同付款款账送快递报采购商品司经理公司李王张刘陈杨赵黄周吴";

/// The same as it is written in Taiwan and Hong Kong.
const TRADITIONAL: &str = "的一是不了在人有我他這個們中來上大為和國地到以說時要就出會可也你對生能而子那得於著下自之年過發後作裡用道行所然家種事成方多經麼去法學如都同現當沒動面起看定天分還進好小部其些主樣理心她本前開但因只從想實日者意無力它與長把機十民第公此已工使情明性知全三又關點正業外將兩高間由問很最重並物手應向頭文體政美相見被利什二等產或新己制身果加西月話合回特代內信表化老給世位次度門任常先海通教兒原東聲提立及比員解水名真論處走義各入幾口認條平系氣題活更別打女變四神總何電數安少報才結反受目太量再感建務做接必場件計管期市直資命山金指許統區保至隊形社便空決治展馬科司五基書非則聽白卻界達光放強即像難且權思王象完設式色路記南品住告類求據程北邊該交規萬取格望覺術領共確傳師觀清今切院讓識候帶導爭運您請謝訂單貨附件發票客戶價格號碼收到郵回覆嗎需聯繫合約付款帳送快遞採購商品公司經理李張劉陳楊趙黃周吳敬啟祝順頌";

/// The most common syllables of Korean.
const KOREAN: &str = "이다는을의에가고하은지한로기사를리어서자도나아인시그대일해정과보수부장것들있제여주게상구요라전조스으니면와원적만안무비신국내성공소경우세동문생화용학발관연러미마방중진모계실개거중선트드합부터까단오위분체결업운표할했습입감급명당영산회회사님께녕안십시오확주문송첨부파일답변견적건금물품배납기간월년요청드립니다";

fn holds(set: &str, letter: char) -> bool {
    set.contains(letter)
}

/// How well a text goes with the language a set of two bytes is for: of a hundred letters beyond ASCII, how many
/// are common there. Signs count neither for nor against.
pub(crate) fn share(set: &'static Encoding, text: &str) -> usize {
    let (mut good, mut all) = (0_usize, 0_usize);
    for letter in text.chars().filter(|letter| !letter.is_ascii()).take(400) {
        let kana = matches!(letter, '\u{3041}'..='\u{30FE}');
        let known = if set == encoding_rs::BIG5 {
            holds(TRADITIONAL, letter)
        } else if set == encoding_rs::EUC_KR {
            holds(KOREAN, letter)
        } else if set == encoding_rs::SHIFT_JIS || set == encoding_rs::EUC_JP {
            kana || holds(TRADITIONAL, letter) || holds(SIMPLIFIED, letter)
        } else {
            holds(SIMPLIFIED, letter)
        };
        if known {
            good += 1;
        }
        if letter.is_alphanumeric() {
            all += 1;
        }
    }
    (good * 100).checked_div(all).unwrap_or(0)
}
