"""Compiled cards in the engine's card language, checked with the engine's own tool.

    convert.py work|dev FRAGARACH_EXE

Writes build/engine/SIDE/*.card (never anything in the engine's folder) and prints counts only: converted or refused,
accepted or rejected by `tcg check`, and, where the engine has the card, whether both have the same normal form.
Details per card go to build/engine/SIDE.tsv; for dev nothing is kept but the counts. Held-out cards are never converted.
"""
import collections, glob, os, re, shutil, subprocess, sys
from common import BUILD, bulk, in_scope, oracle_id, path

ENGINE = path('..')   # the tcgengine repository this folder is in
TCG = os.path.join(ENGINE, 'target/release/tcg')
SUPER = {'Basic', 'Legendary', 'Snow', 'World', 'Ongoing'}
COLORS = dict(W='white', U='blue', B='black', R='red', G='green')
UUID = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}')


def headers_of(c):
    """What is printed on each face besides the text: name, cost, types, power and toughness, loyalty, color indicator."""
    low = lambda ws: ' '.join(w.lower() for w in ws)
    for f in c['card_faces'] if c.get('card_faces') and 'oracle_text' not in c else [c]:
        left, _, right = f.get('type_line', '').partition(' — ')
        words = left.split()
        yield [oracle_id(c), c['layout'], f['name'], f.get('mana_cost', ''), low(w for w in words if w in SUPER),
               low(w for w in words if w not in SUPER), low(right.replace('Time Lord', 'Time-Lord').split()),
               f.get('power', ''), f.get('toughness', ''), f.get('loyalty', ''),
               ' '.join(COLORS[x] for x in f.get('color_indicator') or [])]


def uuid(f):
    m = UUID.search(os.path.basename(f))
    return m[0] if m else None


def tool(command, files):
    """The tool's lines for many files, in batches."""
    out = []
    for i in range(0, len(files), 400):
        p = subprocess.run([TCG, *command, *files[i:i + 400]], capture_output=True, text=True, timeout=300)
        out += [l for l in (p.stdout + p.stderr).split('\n') if l]
    return out


def normal(files):
    """Normal form per file: one call per file would be slow, and a file that fails prints an error line instead."""
    out = {}
    for i in range(0, len(files), 400):
        part = files[i:i + 400]
        p = subprocess.run([TCG, 'ir', '--normal', *part], capture_output=True, text=True, timeout=300)
        lines = [l for l in p.stdout.split('\n') if l.startswith('CardDef')]
        if len(lines) != len(part):
            raise SystemExit(f'{len(part)} files, {len(lines)} results')
        out.update(zip(part, lines))
    return out


def main():
    side, exe = sys.argv[1:]
    if side not in ('work', 'dev'):
        raise SystemExit('work or dev')
    rows = os.path.join(BUILD, f'cards_{side}.tsv')
    wanted = {l.split('\t', 1)[0] for l in open(rows)}
    out = os.path.join(BUILD, 'engine', side)
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    headers = os.path.join(BUILD, 'engine', f'headers_{side}.tsv')
    with open(headers, 'w') as f:
        for c in bulk():
            if in_scope(c) and oracle_id(c) in wanted:
                f.writelines('\t'.join(h) + '\n' for h in headers_of(c))
    text = subprocess.run([exe, 'convert', headers], stdin=open(rows), capture_output=True, text=True, check=True).stdout
    status, files = {}, {}
    for chunk in text.split('>> ')[1:]:
        first, _, body = chunk.partition('\n')
        oid, why = first.split('\t')
        status[oid] = why
        if why == 'ok':
            files[oid] = os.path.join(out, oid + '.card')
            with open(files[oid], 'w') as f:
                f.write(body)
    verdict = {}
    for l in tool(['check'], list(files.values())):
        m = re.match(r'(.*?\.card): (.*)', l)
        if m:
            verdict[uuid(m[1])] = m[2]
    accepted = [o for o in files if o in verdict and not verdict[o].startswith('error')]
    theirs = {}
    for f in sorted(glob.glob(os.path.join(ENGINE, 'cards/oracle/*.card'))):
        if uuid(f) in wanted:
            theirs[uuid(f)] = f
    both = [o for o in accepted if o in theirs]
    ok = {uuid(m[1]) for l in tool(['check'], [theirs[o] for o in both])
          if (m := re.match(r'(.*?\.card): (.*)', l)) and not re.match(r'.*error: ', m[2])}
    both = [o for o in both if o in ok]
    a, b = normal([files[o] for o in both]), normal([theirs[o] for o in both])
    # not compared: the card's id, and the hint that a choice is made out of sight (the engine doesn't read it)
    strip = lambda s: re.sub(r'oracle_id: (None|Some\("[^"]*"\))|hidden: (true|false)', '', s)
    same = {o for o in both if strip(a[files[o]]) == strip(b[theirs[o]])}
    with open(os.path.join(BUILD, 'engine', f'{side}.tsv'), 'w') as f:
        for o, why in status.items():
            f.write('\t'.join([o, why, verdict.get(o, '-'), '-' if o not in both else 'same' if o in same else 'different', theirs.get(o, '-')]) + '\n')
    if side == 'work':      # the engine's own IR of each accepted card, for the tracker
        compiled = normal([files[o] for o in accepted])
        with open(os.path.join(BUILD, 'engine', 'work_ir.tsv'), 'w') as f:
            f.writelines(f'{o}\t{compiled[files[o]]}\n' for o in accepted)
    if side == 'dev':       # blind: nothing that can be read stays
        shutil.rmtree(out)
        os.remove(os.path.join(BUILD, 'engine', 'dev.tsv'))
        os.remove(headers)
    put = lambda k, v: print(f'{k}\t{v}')
    put('engine commit', subprocess.run(['git', '-C', ENGINE, 'rev-parse', '--short', 'HEAD'], capture_output=True, text=True).stdout.strip())
    put('cards with text', len(status))
    put('cards with a complete program', sum(w != 'not compiled' for w in status.values()))
    put('cards converted', len(files))
    put('accepted by the engine', len(accepted))
    put('rejected by the engine', len(files) - len(accepted))
    put('accepted, and the engine has the card', len(both))
    put('same normal form', len(same))
    # tiers (CLAUDE.md, goal): what each card gets, for the cards the engine has (where it can be checked) and for those it
    # lacks (what this project is for). Precision: of the accepted cards the engine has, both checked, how many are the same
    def tier(o):
        if o in accepted:
            return 'accepted by the engine'
        if o in files:
            return 'rejected by the engine'
        return 'not compiled (an unread ability)' if status[o] == 'not compiled' else 'refused by the converter'
    for has in (True, False):
        side_ = 'the engine has' if has else 'the engine lacks'
        cs = [o for o in status if (o in theirs) == has]
        put(f'tier, {side_}: cards', len(cs))
        for k, v in sorted(collections.Counter(map(tier, cs)).items()):
            put(f'tier, {side_}: {k}', v)
    put('tier, the engine has: accepted, both checked', len(both))
    put('tier, the engine has: accepted, the same normal form', len(same))
    put('tier, precision (same of both checked, per mille)', round(1000 * len(same) / len(both)) if both else 0)
    for k, v in sorted(collections.Counter(status.values()).items(), key=lambda x: (-x[1], x[0])):
        if k != 'ok':
            put('refused: ' + k, v)
    kinds = collections.Counter(re.sub(r'`[^`]*`|"[^"]*"|\d+', '_', re.sub(r'.*message: "((?:[^"\\]|\\.)*)".*', r'\1', verdict.get(o, 'no answer')))[:90] for o in files if o not in accepted)
    for k, v in sorted(kinds.items(), key=lambda x: (-x[1], x[0])):
        put('rejected: ' + k, v)


if __name__ == '__main__':
    main()
