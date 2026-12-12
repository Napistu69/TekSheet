#!/usr/bin/env python3
"""Regenerate crates/teksheet-core/src/functions_gen.rs from the IronCalc source in the cargo registry.
Usage: python3 scripts/gen_functions.py ~/.cargo/registry/src/*/ironcalc_base-0.9.1/src/functions/mod.rs"""
import re, sys, os
src = sys.argv[1]
s = open(src).read()
enum = s[s.index('pub enum Function {'):]
enum = enum[:enum.index('\n}\n')]
cat = None; vcat = {}
for line in enum.split('\n')[1:]:
    t = line.strip()
    m = re.match(r'//\s*(.+)', t)
    if m: cat = m.group(1).strip(); continue
    m = re.match(r'([A-Z][A-Za-z0-9]*),', t)
    if m: vcat[m.group(1)] = cat
lk = s[s.index('impl_function_lookup! {'):]
lk = lk[:lk.index('\n}\n')]
pairs = re.findall(r'(r#\w+|\w+)\s*=>\s*(\w+)', lk)
out = ['// Generated from ironcalc_base 0.9.1 (functions/mod.rs) by scripts/gen_functions.py. Do not edit by hand.',
       'use ironcalc::base::language::get_default_language;', '',
       '/// (category, English name) for every function IronCalc implements.',
       "pub fn engine_functions() -> Vec<(&'static str, String)> {",
       '    let f = &get_default_language().functions;', '    vec![']
for field, var in pairs:
    out.append(f'        ("{vcat.get(var) or "Other"}", f.{field}.clone()),')
out += ['    ]', '}', '']
here = os.path.dirname(os.path.abspath(__file__))
open(os.path.join(here, '..', 'crates', 'teksheet-core', 'src', 'functions_gen.rs'), 'w').write('\n'.join(out))
print(len(pairs), 'functions')
