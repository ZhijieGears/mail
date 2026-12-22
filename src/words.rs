//! What mail programs and people write around a message, in many languages. All in small letters.

/// Verbs of the line above a quoted message: "On … Ann wrote:".
pub(crate) const WROTE: [&str; 41] = [
    "wrote", "writes", "schrieb", "geschrieben", "écrit", "escribió", "escribio", "escribi", "ha scritto", "scrisse",
    "escreveu", "schreef", "geschreven", "skrev", "napisał", "pisze", "napsal", "napísal", "írta", "a scris",
    "έγραψε", "написал", "пишет", "писал", "писав", "написав", "пише", "yazdı", "kirjoitti", "đã viết", "menulis",
    "เขียน", "写道", "寫道", "写到", "書きました", "작성", "כתב", "كتب", "napisao", "kirjutas",
];

/// With what such a line begins, followed by a space.
pub(crate) const LEADS: [&str; 24] = [
    "on ", "am ", "at ", "le ", "el ", "il ", "em ", "op ", "den ", "dne ", "dňa ", "w dniu ", "dnia ", "на ", "в ",
    "vào ", "pada ", "στις ", "ב-", "في ", "în ", "la ", "在", "于",
];

/// Words between dashes, or alone on a line, above a message that follows as it was.
pub(crate) const PARTED: [&str; 44] = [
    "original message",
    "original-nachricht",
    "originalnachricht",
    "original appointment",
    "replied message",
    "forwarded message",
    "forward message",
    "forwarded by",
    "forwarded mail",
    "ursprüngliche nachricht",
    "weitergeleitete nachricht",
    "message d'origine",
    "message d’origine",
    "message original",
    "message transféré",
    "mensaje original",
    "mensaje reenviado",
    "messaggio originale",
    "messaggio inoltrato",
    "mensagem original",
    "mensagem encaminhada",
    "oorspronkelijk bericht",
    "doorgestuurd bericht",
    "ursprungligt meddelande",
    "originalmeddelande",
    "vidarebefordrat meddelande",
    "opprinnelig melding",
    "oprindelig meddelelse",
    "alkuperäinen viesti",
    "wiadomość oryginalna",
    "oryginalna wiadomość",
    "přeposlaná zpráva",
    "původní zpráva",
    "исходное сообщение",
    "пересылаемое сообщение",
    "orijinal mesaj",
    "原始邮件",
    "邮件原件",
    "原始郵件",
    "回复的原邮件",
    "转发的邮件",
    "转发邮件信息",
    "元のメッセージ",
    "원본 메시지",
];

/// The same without dashes, a whole line.
pub(crate) const BEGINS: [&str; 12] = [
    "begin forwarded message",
    "anfang der weitergeleiteten nachricht",
    "début du message réexpédié",
    "inicio del mensaje reenviado",
    "inizio messaggio inoltrato",
    "início da mensagem encaminhada",
    "begin doorgestuurd bericht",
    "vidarebefordrat brev",
    "начало переадресованного сообщения",
    "开始转发的邮件",
    "開始轉寄郵件",
    "転送されたメッセージ",
];

/// Fields of the header that is copied above a quoted message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Label {
    From,
    Sent,
    To,
    Copy,
    Subject,
}

pub(crate) const LABELS: [(Label, &[&str]); 5] = [
    (
        Label::From,
        &[
            "from", "von", "de", "da", "van", "från", "fra", "lähettäjä", "od", "от", "від", "gönderen", "kimden",
            "发件人", "寄件者", "寄件人", "差出人", "送信者", "보낸 사람", "보낸사람", "feladó", "от кого", "de la",
            "από", "מאת", "من", "từ", "dari", "จาก", "发信人", "expéditeur", "remitente",
        ],
    ),
    (
        Label::Sent,
        &[
            "sent", "date", "gesendet", "datum", "envoyé", "enviado", "enviado el", "fecha", "inviato", "data",
            "verzonden", "skickat", "sendt", "dato", "lähetetty", "päivämäärä", "wysłano", "wysłane", "odesláno",
            "odoslané", "отправлено", "дата", "надіслано", "gönderildi", "gönderilme tarihi", "tarih", "发送时间",
            "发送日期", "日期", "时间", "寄件日期", "傳送時間", "送信日時", "日時", "日付", "보낸 날짜", "날짜",
            "elküldve", "dátum", "trimis", "ημερομηνία", "στάλθηκε", "נשלח", "تاريخ", "ngày", "đã gửi", "tanggal",
            "enviada em", "enviado em", "envoyé le", "enviada",
        ],
    ),
    (
        Label::To,
        &[
            "to", "an", "à", "a", "para", "per", "aan", "till", "til", "vastaanottaja", "do", "komu", "кому", "kime",
            "alıcı", "收件人", "收件者", "宛先", "받는 사람", "받는사람", "címzett", "către", "προς", "אל", "إلى",
            "đến", "kepada", "destinataire", "destinatario",
        ],
    ),
    (
        Label::Copy,
        &[
            "cc", "kopie", "kopia", "kopi", "copia", "copie", "抄送", "副本", "참조", "копия", "másolatot kap", "dw",
            "bilgi", "bcc",
        ],
    ),
    (
        Label::Subject,
        &[
            "subject", "betreff", "objet", "asunto", "oggetto", "assunto", "onderwerp", "ämne", "emne", "aihe",
            "temat", "předmět", "predmet", "тема", "konu", "主题", "主旨", "標題", "标题", "件名", "제목", "tárgy",
            "subiect", "θέμα", "נושא", "موضوع", "chủ đề", "perihal", "subjek",
        ],
    ),
];

/// With what a letter closes, a whole line; the name follows.
pub(crate) const CLOSING: [&str; 74] = [
    "best regards", "kind regards", "regards", "warm regards", "with kind regards", "with best regards", "best",
    "many thanks", "thanks", "thank you", "thanks and regards", "thanks & regards", "cheers", "sincerely",
    "yours sincerely", "sincerely yours", "yours faithfully", "yours truly", "br", "mit freundlichen grüßen",
    "mit freundlichem gruß", "mit freundlichen grüssen", "freundliche grüße", "freundliche grüsse", "mfg",
    "viele grüße", "beste grüße", "schöne grüße", "liebe grüße", "herzliche grüße", "vg", "gruß", "cordialement",
    "bien cordialement", "bien à vous", "salutations", "sincères salutations", "saludos", "saludos cordiales",
    "un saludo", "un cordial saludo", "atentamente", "cordiali saluti", "distinti saluti", "saluti",
    "atenciosamente", "cumprimentos", "melhores cumprimentos", "att", "met vriendelijke groet",
    "met vriendelijke groeten", "groeten", "med vänlig hälsning", "vänliga hälsningar", "med venlig hilsen",
    "med vennlig hilsen", "ystävällisin terveisin", "pozdrawiam", "z poważaniem", "s pozdravem", "üdvözlettel",
    "с уважением", "saygılarımla", "祝好", "此致", "敬礼", "顺颂商祺", "商祺", "谢谢", "敬具",
    "よろしくお願いいたします", "よろしくお願いします", "감사합니다", "cu stimă",
];

/// Lines a telephone or a program puts under a message: with what they begin or end.
pub(crate) const DEVICE: [&str; 32] = [
    "sent from my ", "sent from outlook", "sent from mail for", "get outlook for ", "sent via ", "sent with ",
    "von meinem ", "gesendet von ", "gesendet mit ", "diese nachricht wurde von meinem", "envoyé de mon ",
    "envoyé depuis ", "envoyé à partir de", "enviado desde ", "obtener outlook", "enviado do ", "enviado a partir do ",
    "inviato da ", "verstuurd vanaf ", "verzonden vanaf ", "skickat från ", "sendt fra ", "lähetetty ", "wysłane z ",
    "wysłano z ", "odesláno z ", "отправлено с ", "发自我的", "从我的", "從我的", "获取 outlook", "发送自 ",
];
pub(crate) const DEVICE_END: [&str; 4] = ["から送信", "에서 보냄", "'dan gönderildi", "’dan gönderildi"];

/// What stands before the subject of an answer.
pub(crate) const ANSWER: [&str; 30] = [
    "re", "aw", "antw", "antwort", "sv", "vs", "vá", "odp", "odpověď", "ynt", "yan", "r", "rif", "res", "回复", "答复",
    "回覆", "回覆", "回信", "답장", "отв", "ответ", "bls", "atb", "ref", "απ", "σχετ", "رد", "השב", "trả lời",
];
/// What stands before the subject of a message passed on.
pub(crate) const FORWARD: [&str; 24] = [
    "fw", "fwd", "wg", "tr", "rv", "enc", "i", "vb", "vl", "videresendt", "doorst", "pd", "ilt", "转发", "轉寄", "轉發",
    "転送", "전달", "пересл", "fs", "továbbítás", "προωθ", "إعادة توجيه", "chuyển tiếp",
];

/// How the subject of an answer begins that a program writes while somebody is away.
pub(crate) const AWAY: [&str; 38] = [
    "out of office", "out of the office", "automatic reply", "auto reply", "auto-reply", "autoreply",
    "auto response", "automatische antwort", "abwesenheitsnotiz", "abwesenheit", "réponse automatique",
    "absence du bureau", "respuesta automática", "fuera de la oficina", "risposta automatica", "fuori sede",
    "resposta automática", "ausência temporária", "automatisch antwoord", "afwezig", "autosvar", "automatiskt svar",
    "automatisk svar", "fraværende", "automaattinen vastaus", "odpowiedź automatyczna", "automatická odpověď",
    "автоответ", "автоматический ответ", "otomatik yanıt", "自动回复", "自動回覆", "自动答复", "自動返信", "自動応答",
    "부재 중", "자동 회신", "不在",
];

/// How the subject of a failure begins or what it holds, where the report itself is not in the form of RFC 3464.
pub(crate) const FAILED: [&str; 26] = [
    "undeliverable", "undelivered mail", "delivery status notification (failure)", "delivery failure",
    "delivery has failed", "mail delivery failed", "mail delivery failure", "failure notice", "returned mail",
    "message undeliverable", "delivery notification: delivery has failed", "unzustellbar", "nicht zugestellt",
    "non remis", "échec de la remise", "no se puede entregar", "no entregado", "non recapitabile", "não entregue",
    "onbestelbaar", "недоставленное", "系统退信", "退信通知", "退信", "未传递", "配信不能",
];
