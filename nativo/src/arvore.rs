//! Arquivo do KiCad (listas entre parênteses) para JSON: o leitor de JSON do Python monta as listas muito mais rápido.

pub fn para_json(t: &[u8]) -> Result<Vec<u8>, i32> {
    let mut s = Vec::with_capacity(t.len() + t.len() / 2);
    s.push(b'[');
    let (mut fundo, mut virgula, mut i) = (0usize, false, 0usize);
    while i < t.len() {
        match t[i] {
            b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c => i += 1,
            b'(' => {
                if virgula {
                    s.push(b',');
                }
                s.push(b'[');
                virgula = false;
                fundo += 1;
                i += 1;
            }
            b')' => {
                if fundo == 0 {
                    return Err(1);
                }
                fundo -= 1;
                s.push(b']');
                virgula = true;
                i += 1;
            }
            b'"' => {
                if virgula {
                    s.push(b',');
                }
                s.push(b'"');
                i += 1;
                loop {
                    let c = *t.get(i).ok_or(2)?;
                    i += 1;
                    match c {
                        b'"' => break,
                        b'\\' => {
                            let d = *t.get(i).ok_or(2)?;
                            i += 1;
                            if matches!(d, b'"' | b'\\' | b'n') {
                                s.extend_from_slice(&[b'\\', d]);
                            } else {
                                s.extend_from_slice(b"\\\\");
                                letra(&mut s, d);
                            }
                        }
                        _ => letra(&mut s, c),
                    }
                }
                s.push(b'"');
                virgula = true;
            }
            _ => {
                if virgula {
                    s.push(b',');
                }
                s.push(b'"');
                while i < t.len() && !matches!(t[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c | b'(' | b')' | b'"') {
                    if t[i] == b'\\' {
                        s.push(b'\\');
                    }
                    letra(&mut s, t[i]);
                    i += 1;
                }
                s.push(b'"');
                virgula = true;
            }
        }
    }
    if fundo != 0 || s.len() == 1 {
        return Err(2);
    }
    s.push(b']');
    Ok(s)
}

fn letra(s: &mut Vec<u8>, c: u8) {
    if c < 0x20 {
        s.extend_from_slice(format!("\\u{c:04x}").as_bytes());
    } else {
        s.push(c);
    }
}

#[cfg(test)]
mod testes {
    use super::para_json;

    #[test]
    fn listas_textos_e_erros() {
        let j = |t: &str| para_json(t.as_bytes()).map(|v| String::from_utf8(v).unwrap());
        assert_eq!(j("(a (b 1.5 \"x y\") c)").unwrap(), r#"[["a",["b","1.5","x y"],"c"]]"#);
        assert_eq!(j(r#"("a\"b\\c\n" "ç" ())"#).unwrap(), r#"[["a\"b\\c\n","ç",[]]]"#);
        assert_eq!(j("(\"1\n2\\t\")").unwrap(), "[[\"1\\u000a2\\\\t\"]]");
        assert_eq!(j("(a))"), Err(1));
        assert_eq!(j("(a (b)"), Err(2));
        assert_eq!(j("(a \"b"), Err(2));
        assert_eq!(j(""), Err(2));
    }
}
