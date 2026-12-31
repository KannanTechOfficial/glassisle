//! The words that calls are known by, and those on the buttons to answer them. The same on every system.

// What the words say. The 16 languages of the widgets: en cs de es fr hu it ja ko pl pt ru tr vi zh-cn zh-tw. These are
// the usual words for it, not taken from the programs, so a program may word it differently and then is not recognised.

/// "Incoming voice call", "incoming video call": nobody types that by chance.
pub(crate) const RINGS: &[&str] = &[
    "incoming voice call", "incoming video call", "příchozí hlasový hovor", "příchozí videohovor", "eingehender sprachanruf", "eingehender videoanruf",
    "llamada de voz entrante", "videollamada entrante", "appel vocal entrant", "appel vidéo entrant", "bejövő hanghívás", "bejövő videóhívás",
    "chiamata vocale in arrivo", "videochiamata in arrivo", "音声通話の着信", "ビデオ通話の着信", "음성 통화 수신", "영상 통화 수신",
    "przychodzące połączenie głosowe", "przychodzące połączenie wideo", "chamada de voz recebida", "chamada de vídeo recebida",
    "входящий голосовой звонок", "входящий видеозвонок", "gelen sesli arama", "gelen görüntülü arama", "cuộc gọi thoại đến", "cuộc gọi video đến",
    "语音通话来电", "视频通话来电", "語音通話來電", "視訊通話來電",
];
/// A bare "incoming call".
pub(crate) const PLAIN: &[&str] = &[
    "incoming call", "příchozí hovor", "eingehender anruf", "llamada entrante", "appel entrant", "bejövő hívás", "chiamata in arrivo", "着信", "着信中",
    "수신 전화", "전화 수신", "połączenie przychodzące", "przychodzące połączenie", "chamada recebida", "входящий звонок", "входящий вызов",
    "gelen arama", "cuộc gọi đến", "来电", "來電",
];
/// "Somebody is calling", with `{}` for who.
pub(crate) const CALLING: &[&str] = &[
    "{} is calling", "{} is calling you", "{} vám volá", "{} ruft an", "{} ruft dich an", "{} te está llamando", "{} vous appelle", "{} t'appelle",
    "{} hív", "{} ti sta chiamando", "{}さんから着信", "{}から着信", "{}님이 전화를 걸고 있습니다", "{} dzwoni", "{} está ligando", "{} está te ligando",
    "{} звонит вам", "{} arıyor", "{} đang gọi", "{}正在呼叫你", "{}正在呼叫您",
];

/// Without the dots at the end, in small letters.
pub(crate) fn bare(s: &str) -> String {
    s.trim().trim_end_matches(['.', '…', '!', '。', '！']).trim().to_lowercase()
}
/// Who is named in "… is calling".
pub(crate) fn caller_in(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches(['.', '…', '!', '。', '！']).trim();
    // The longest ending first, so that "you" does not end up in the name.
    let mut all: Vec<&str> = CALLING.to_vec();
    all.sort_by_key(|c| std::cmp::Reverse(c.len()));
    all.into_iter().find_map(|form| {
        let end = &form[2..];
        let at = s.len().checked_sub(end.len())?;
        let (name, tail) = (s.get(..at)?, s.get(at..)?);
        (tail.to_lowercase() == end && !name.trim().is_empty()).then(|| name.trim().to_string())
    })
}
pub(crate) fn is_phrase(s: &str, plain: bool) -> bool {
    let s = bare(s);
    RINGS.contains(&s.as_str()) || (plain && PLAIN.contains(&s.as_str()))
}

// Which button is which.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Answer,
    Decline,
}
pub(crate) const ACCEPT: &[&str] = &[
    "accept", "answer", "accept call", "answer call", "accept audio call", "accept with audio", "join call", "přijmout", "zvednout", "annehmen", "akzeptieren", "abheben",
    "aceptar", "contestar", "accepter", "répondre", "décrocher", "elfogadás", "fogadás", "accetta", "rispondi", "応答", "応答する", "承諾", "出る", "수락", "받기", "odbierz",
    "przyjmij", "zaakceptuj", "aceitar", "atender", "принять", "ответить", "kabul et", "yanıtla", "cevapla", "chấp nhận", "trả lời", "接听", "接受", "接聽",
];
pub(crate) const DECLINE: &[&str] = &[
    "decline", "reject", "decline call", "reject call", "odmítnout", "ablehnen", "rechazar", "refuser", "elutasítás", "rifiuta", "拒否", "拒否する", "辞退", "거절",
    "odrzuć", "recusar", "rejeitar", "отклонить", "reddet", "từ chối", "拒绝", "拒絕",
];
/// Answering must never turn a camera on.
pub(crate) const VIDEO: &[&str] = &["video", "vidéo", "vídeo", "wideo", "camera", "ビデオ", "영상", "видео", "görüntülü", "视频", "視訊"];

pub(crate) fn has_video(s: &str) -> bool {
    let s = s.to_lowercase();
    VIDEO.iter().any(|v| s.contains(v))
}
pub(crate) fn kind_by_name(label: &str) -> Option<Kind> {
    let l = bare(label);
    if ACCEPT.contains(&l.as_str()) {
        Some(Kind::Answer)
    } else if DECLINE.contains(&l.as_str()) {
        Some(Kind::Decline)
    } else {
        None
    }
}
/// By an automation id, or what a button passes back to its program.
pub(crate) fn kind_by_id(id: &str) -> Option<Kind> {
    let id = id.to_lowercase();
    let yes = id.contains("accept") || id.contains("answer");
    let no = id.contains("decline") || id.contains("reject") || id.contains("hangup");
    match (yes, no) {
        (true, false) => Some(Kind::Answer),
        (false, true) => Some(Kind::Decline),
        _ => None,
    }
}
