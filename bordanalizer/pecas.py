"""O que cada componente e cada rede é: tipo do componente, GND, alimentação ou sinal."""
from __future__ import annotations

import re

_GND = re.compile(r"^/?(A|D|P|S|C)?GND(A|D|PWR|REF)?\d*$|^/?V[SE][SE](A|D)?$|^/?EARTH$|^/?0V$", re.I)
_TENSAO = re.compile(r"(?<![\w.])([+-]?)(\d{1,2})(?:[.,](\d{1,3})V?|V(\d{1,3})?)(?![A-Za-z0-9])", re.I)
# VDD_3V3, VCC_1V8_IO, P3V3, P3P3V: jeito comum em placa de empresa
_TENSAO2 = re.compile(r"(?:^|[_/.-])P?(\d{1,2})(?:V(\d{1,3})?|P(\d{1,3})V)(?![A-Za-z0-9])", re.I)
_NAO_ALIM = re.compile(r"(?:^|[_/.-])(N?EN|ENABLE|SENSE|SNS|N?PG|PGOOD|PWRGD|OK|DET|MON|ADC|FB|CTRL|SW|LED|N?RST|FAULT|FLT|ON|OFF)\d*(?:$|[_/.-])", re.I)
# sinal com a tensão do nível lógico no nome (I2C_SCL_1V8, DATA_5V): não é alimentação
_SINAL = re.compile(r"(?:^|[_/.-])(SCL|SDA|S?CLK|SCK|MOSI|MISO|TXD?|RXD?|CTS|RTS|DATA|DIN|DOUT|CS|INT|IRQ|MCLR|N?RESET|FEEDBACK|GPIO|IO)\d*(?:$|[_/.-])", re.I)
_ALIM = re.compile(r"^/?(\+|V(CC|DD|BUS|BAT|IN|SYS|OUT|REF|AA|IO|EE|PP|DDA|DDIO|CORE)\b|VCC|VDD|VBUS|VBAT|AVDD|DVDD|AVCC|DVCC|PWR)", re.I)

_TIPOS = [
    ("esd", re.compile(r"PESD|USBLC|SM[ABC]J\d|SM712|SM24CAN|TPD\dE|PRTR5|\bESD|NUP\d{4}|SP05|SRV05|CDSOT|\bTVS|P6KE|RCLAMP|ESDCAN|IP4220", re.I)),
    ("can", re.compile(r"TJA1\d{3}|SN65HVD\d|MCP25[56]\d|TCAN\d|ISO105\d|SIT10\d\d|TLE\d{4}|MAX305\d|VP230", re.I)),
    ("regulador", re.compile(r"TLV7\d|AMS1117|L[MD]1117|NCP1117|AZ1117|LM78|L78|78[LM]?\d\d|LM317|MIC5\d|AP2112|AP73|XC62|HT7[1358]|ME6211|LP5907|LP298|MCP170|TPS7|SPX3819|RT9\d|MCP182|TC1262|NCP71\d|NCP51\d\d\d|TPS7A|TLV7|LT176\d|LT308\d|LM29[34]\d|ADP1\d\d|NCP5\d\d", re.I)),
    ("chaveado", re.compile(r"LM25\d\d|MPM?\d{4}|TPSM|LMZ|LTM\d|TPS5\d|TPS6\d|MT36\d\d|AP6\d{3}|XL\d{4}|MC34063|LMR\d|AOZ\d", re.I)),
    ("micro", re.compile(r"STM32|STM8|ATMEGA|ATTINY|PIC\d|DSPIC|ESP32|ESP8266|RP20\d\d|CH32|CH55|GD32|NRF5|ATSAM|SAMD|LPC\d|MSP430|MKL\d|EFM", re.I)),
]

NOMES = {
    "esd": "Proteção contra ESD", "can": "Transceptor CAN", "regulador": "Regulador de tensão", "chaveado": "Conversor chaveado",
    "micro": "Microcontrolador", "ci": "Circuito integrado", "cristal": "Cristal", "fusivel": "Fusível",
    "conector": "Conector", "resistor": "Resistor", "capacitor": "Capacitor", "indutor": "Indutor ou ferrite",
    "led": "LED", "diodo": "Diodo", "transistor": "Transistor", "chave": "Chave ou botão",
    "teste": "Ponto de teste", "mecanica": "Peça mecânica", "outro": "Componente",
}

# nós internos dos conversores: têm tensão no nome, mas não alimentam nada
_NO_INTERNO = re.compile(r"[_/.-](SW|LX|FB|FEEDBACK|DET|MON|ADC|BS|BST|BOOT|SS|EN|PG|PGOOD|SENSE|SNS|COMP|ISET|ILIM|RT|TRK)\d*$", re.I)


def eh_gnd(rede):
    return bool(rede) and bool(_GND.match(rede.strip()))


def sem_conexao(rede):
    return not rede or rede.lower().startswith("unconnected")


def tensao_do_nome(rede):
    """+3.3V, 3V3, +5V, VBUS -> volts. None se o nome não disser."""
    if eh_gnd(rede) or not rede:
        return None
    n = rede.strip().lstrip("/")
    m = _TENSAO.search(n)
    if m and (n[0] in "+-" or not _NAO_ALIM.search(n)):
        frac = m.group(3) or m.group(4) or "0"
        v = float(f"{m.group(2)}.{frac}")
        return -v if m.group(1) == "-" else v
    m = None if _NAO_ALIM.search(n) else _TENSAO2.search(n)
    if m:
        return float(f"{m.group(1)}.{m.group(2) or m.group(3) or '0'}")
    return 5.0 if re.match(r"^VBUS(?!\d)", n, re.I) else None


def tipo(p):
    ref = re.match(r"[A-Za-z]*", p.ref).group(0).upper()
    texto = f"{p.valor} {p.encapsulamento}"
    if ref == "TP" or "TestPoint" in p.encapsulamento:
        return "teste"
    if ref in ("NT", "REF", "H", "MH", "G", "LOGO", "FID", "") or "MountingHole" in p.encapsulamento or p.encapsulamento.startswith("LOGO"):
        return "mecanica"
    if ref in ("R", "RN", "RV"):
        return "resistor"
    if ref == "C":
        return "capacitor"
    if ref in ("L", "FB"):
        return "indutor"
    if ref == "F":
        return "fusivel"
    if ref == "X" and "crystal" not in texto.lower() and (not 2 <= len(p.pinos) <= 4 or re.search(r"USB|JST|CONN|HEADER|TERMINAL|D-?SUB|RJ\d|MOLEX|SCREW|JACK|BATT", texto, re.I)):
        return "conector" if len(p.pinos) > 1 or any(eh_gnd(n) or _alimenta(n) for n in p.pinos.values()) else "teste"
    if ref in ("Y", "X", "XTAL") or "crystal" in texto.lower():
        return "cristal"
    if ref in ("J", "P", "CN", "CON", "USB", "XS", "K") and len(p.pinos) > 0:
        # um contato só, com sinal: é ponto de teste com nome de conector
        return "teste" if len(p.pinos) == 1 and not any(eh_gnd(n) or _alimenta(n) for n in p.pinos.values()) else "conector"
    if ref in ("SW", "S", "BTN", "JP"):
        return "chave"
    for nome, rx in _TIPOS:
        if rx.search(p.valor):
            return nome
    if ref in ("D", "LED"):
        return "led" if "LED" in texto.upper() else "diodo"
    if ref == "Q":
        return "transistor"
    return "ci" if ref in ("U", "IC") else "outro"


def _alimenta(rede):
    fim = rede.rsplit("/", 1)[-1]           # "/VPP/MCLR" é o sinal MCLR da folha VPP
    return bool(_ALIM.match(fim)) or tensao_do_nome(rede) is not None and not _SINAL.search(fim)


class Catalogo:
    """Tipos das peças e papel das redes de uma placa."""

    def __init__(self, placa):
        self.placa = placa
        self.tipo = {r: tipo(p) for r, p in placa.pecas.items()}
        self.na_rede = {}
        for r, p in placa.pecas.items():
            if not p.montada:
                continue        # DNP: está no desenho, mas não vai para a placa
            for pino, rede in p.pinos.items():
                self.na_rede.setdefault(rede, []).append((r, pino))
        self.alimentacao = {}       # rede -> tensão sugerida (ou None)
        self.origem_alim = {}       # rede derivada -> rede de onde veio o palpite
        for rede in placa.redes:
            if not eh_gnd(rede) and not _NO_INTERNO.search(rede) and _alimenta(rede):
                self.alimentacao[rede] = tensao_do_nome(rede)
        # do outro lado de um fusível ou ferrite, a alimentação continua sendo alimentação
        mudou = True
        while mudou:
            mudou = False
            for r, p in placa.pecas.items():
                if self.tipo[r] not in ("fusivel", "indutor"):
                    continue
                redes = [n for n in set(p.pinos.values()) if not eh_gnd(n) and not sem_conexao(n)]
                if len(redes) == 2:
                    for a, b in (redes, redes[::-1]):
                        # do outro lado do indutor de um conversor fica o nó que chaveia, que não é alimentação
                        no_sw = self.tipo[r] == "indutor" and self._chaveia(r, b)
                        if a in self.alimentacao and b not in self.alimentacao and not no_sw and not _NO_INTERNO.search(b):
                            self.alimentacao[b] = self.alimentacao[a]
                            self.origem_alim[b] = a
                            mudou = True

    def _chaveia(self, r, no):
        """Nó de comutação: do outro lado do indutor há um conversor, ou um CI ou transistor sem capacitor para o GND."""
        tipos = {self.tipo[q] for q, _ in self.na_rede.get(no, [])}
        if "chaveado" in tipos:
            return True
        p = self.placa.pecas[r]
        if not p.ref.upper().startswith("L") or re.search(r"ferrite|bead|ohm|@|BLM", f"{p.valor} {p.encapsulamento}", re.I) or not tipos & {"ci", "transistor", "micro"}:
            return False
        return not any(self.tipo[q] == "capacitor" and any(eh_gnd(n) for n in self.placa.pecas[q].pinos.values()) for q, _ in self.na_rede.get(no, []))

    def refs(self, *tipos):
        return [r for r in sorted(self.tipo, key=_ordem) if self.tipo[r] in tipos]

    def vizinhos(self, rede, *tipos):
        return [(r, p) for r, p in self.na_rede.get(rede, []) if self.tipo[r] in tipos]


def _ordem(ref):
    m = re.match(r"([A-Za-z*]*)(\d*)", ref)
    return m.group(1), int(m.group(2) or 0), ref
