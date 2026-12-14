"""Size of the grammar: categories, functions, idioms (from the abstract syntax sources)."""
import os, re
from common import GENERATED, RESULTS, path, write_json


def funs(p):
    s = re.sub(r'--.*', '', open(p).read())
    body = s.split('fun\n', 1)[1]
    return [(f.strip(), t.strip()) for names, t in re.findall(r'([\w,\s]+?):([^;]+);', body) for f in names.split(',')]


def cats(p):
    s = re.sub(r'--.*', '', open(p).read())
    return re.findall(r'\w+', s.split('cat\n', 1)[1].split('fun\n')[0])


hand, lex = funs(path('grammar/Oracle.gf')), funs(os.path.join(GENERATED, 'gf/Lexicon.gf'))
idioms = sorted(f for f, _ in hand if f.startswith('Idiom'))
out = dict(hand_written_categories=len(cats(path('grammar/Oracle.gf'))), lexical_categories=len(cats(path('grammar/Cats.gf'))),
           hand_written_functions=len(hand), idioms=idioms, generated_lexical_functions=len(lex))
write_json(os.path.join(RESULTS, 'grammar.json'), out)
print(out)
