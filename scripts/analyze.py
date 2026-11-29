#!/usr/bin/env python3
"""Calibrate the selector using Criterion medians; report held-out results."""
import csv
import json
import math
import sys
from pathlib import Path

ROOT = Path('results')
CRITERION = Path('target/criterion')
STRATEGIES = ('seq_hash', 'par_hash', 'seq_vector', 'atomic', 'local_vector', 'hybrid')
SEQ = ('seq_hash', 'seq_vector')


def read_csv(path):
    with path.open(newline='') as f:
        return list(csv.DictReader(f))


def write_csv(path, rows, fields):
    with path.open('w', newline='') as f:
        writer = csv.DictWriter(f, fieldnames=fields, extrasaction='ignore')
        writer.writeheader()
        writer.writerows(rows)


def read_measurement(workload, strategy, threads):
    path = CRITERION / workload['workload'] / strategy / str(threads) / 'new' / 'estimates.json'
    if not path.is_file():
        raise SystemExit(f'Missing benchmark: {path}. Run the appropriate full benchmark phase first.')
    median = json.loads(path.read_text())['median']
    ci = median['confidence_interval']
    ns = float(median['point_estimate'])
    if not math.isfinite(ns) or ns <= 0:
        raise SystemExit(f'Invalid measurement: {path}')
    return dict(workload=workload['workload'], set=workload['set'], n=int(workload['n']),
                groups=int(workload['groups']), skew_percent=int(workload['skew_percent']),
                seed=int(workload['seed']), hot_fraction=float(workload['hot_fraction']),
                chunk_size=int(workload['chunk_size']), strategy=strategy, threads=threads,
                median_ms=ns/1e6, lower_ms=float(ci['lower_bound'])/1e6,
                upper_ms=float(ci['upper_bound'])/1e6, throughput_mrows_s=int(workload['n'])/ns*1000)


def fixed_results(workloads):
    rows = []
    for w in workloads:
        for s in STRATEGIES:
            for p in map(int, w['threads'].split(';')):
                if s in SEQ and p != 1:
                    continue
                rows.append(read_measurement(w, s, p))
    return rows


def calibrate(workloads, rows):
    rules = []
    for w in workloads:
        if w['set'] != 'cal':
            continue
        winner = min((r for r in rows if r['workload'] == w['workload']), key=lambda r: r['median_ms'])
        rules.append(winner)
        print(f"{w['workload']}: {winner['strategy']} / {winner['threads']} thread(s) / {winner['median_ms']:.3f} ms")
    if not rules:
        raise SystemExit('No calibration workloads found.')
    write_csv(ROOT/'selector.csv', rules, ['n','groups','hot_fraction','strategy','threads'])
    print('Saved results/selector.csv (calibration workloads only).')


def geometric_mean(xs):
    return math.exp(sum(math.log(x) for x in xs)/len(xs))


def report(workloads, rows):
    selections = {r['workload']:r for r in read_csv(ROOT/'selected.csv')}
    hold = [w for w in workloads if w['set']=='hold']
    if not hold:
        raise SystemExit('No held-out workloads found.')
    adaptive = []
    heldout = []
    for w in hold:
        r = read_measurement(w, 'adaptive', 'selected')
        choice = selections[w['workload']]
        r['selected_strategy'] = choice['strategy']
        r['selected_threads'] = int(choice['threads'])
        adaptive.append(r)
        fixed = [x for x in rows if x['workload']==w['workload']]
        oracle = min(fixed, key=lambda x:x['median_ms'])
        selected_fixed = next(x for x in fixed if x['strategy']==r['selected_strategy'] and x['threads']==r['selected_threads'])
        heldout.append(dict(workload=w['workload'], selected_strategy=r['selected_strategy'], selected_threads=r['selected_threads'],
                            adaptive_ms=r['median_ms'], selected_fixed_ms=selected_fixed['median_ms'],
                            oracle_strategy=oracle['strategy'], oracle_threads=oracle['threads'], oracle_ms=oracle['median_ms'],
                            adaptive_over_oracle=r['median_ms']/oracle['median_ms']))
    allrows = rows+adaptive
    fields = list(rows[0]) + ['selected_strategy','selected_threads']
    write_csv(ROOT/'timings.csv', allrows, fields)
    write_csv(ROOT/'heldout.csv', heldout, list(heldout[0]))
    best = []
    for w in workloads:
        fixed = [r for r in rows if r['workload']==w['workload']]
        winner = min(fixed,key=lambda r:r['median_ms'])
        baseline = next(r for r in fixed if r['strategy']=='seq_hash')
        best.append(dict(workload=w['workload'], set=w['set'], strategy=winner['strategy'], threads=winner['threads'],
                         median_ms=winner['median_ms'], speedup_vs_seq_hash=baseline['median_ms']/winner['median_ms']))
    write_csv(ROOT/'winners.csv',best,list(best[0]))
    comparison = []
    for s,p in sorted({(r['strategy'],r['threads']) for r in rows}):
        ratios = [next(r['median_ms'] for r in rows if r['workload']==h['workload'] and r['strategy']==s and r['threads']==p)/h['oracle_ms'] for h in heldout]
        comparison.append((f'{s}/{p}',geometric_mean(ratios)))
    comparison.append(('adaptive',geometric_mean([h['adaptive_over_oracle'] for h in heldout])))
    comparison.sort(key=lambda x:x[1])
    lines = ['# Measured results', '', 'Criterion median time per invocation; milliseconds. Lower is better.','',
             '## Fastest fixed plan per workload','', '| Workload | Strategy | Threads | Median ms | Speedup vs sequential hash |','|---|---|---:|---:|---:|']
    for r in best:
        lines.append(f"| {r['workload']} | {r['strategy']} | {r['threads']} | {r['median_ms']:.3f} | {r['speedup_vs_seq_hash']:.2f}x |")
    lines += ['', '## Held-out selector evaluation','', '| Workload | Selected plan | Adaptive ms | Best fixed plan | Best fixed ms | Adaptive / best fixed |','|---|---|---:|---|---:|---:|']
    for h in heldout:
        lines.append(f"| {h['workload']} | {h['selected_strategy']}/{h['selected_threads']} | {h['adaptive_ms']:.3f} | {h['oracle_strategy']}/{h['oracle_threads']} | {h['oracle_ms']:.3f} | {h['adaptive_over_oracle']:.2f}x |")
    lines += ['', '## Geometric mean of held-out runtime ratios to best measured fixed plan','', '| Plan | Ratio |','|---|---:|']
    for name,ratio in comparison:
        lines.append(f'| {name} | {ratio:.3f}x |')
    lines += ['', 'The best fixed plan is a retrospective reference, not a deployable oracle. Ratios below 1 can occur due to measurement noise. Adaptive timings include sampling and selection; differences from fixed timings are not a pure measurement of selector overhead.']
    if (ROOT/'phases.csv').exists():
        lines += ['', '## Diagnostic phase timings', '', '| Workload | Threads | Partial maps | Partial entries | Build ms | Merge ms |','|---|---:|---:|---:|---:|---:|']
        for r in read_csv(ROOT/'phases.csv'):
            lines.append(f"| {r['workload']} | {r['threads']} | {r['partial_maps']} | {r['partial_entries']} | {float(r['aggregation_ms']):.3f} | {float(r['merging_ms']):.3f} |")
        lines += ['', 'Each phase is the median of seven repeated measurements. This is the explicit-chunk diagnostic implementation, not the original fused fold/reduce implementation.']
    text = '\n'.join(lines)+'\n'
    (ROOT/'summary.md').write_text(text)
    print(text)
    plots(rows, heldout)


def plots(rows, heldout):
    try:
        import matplotlib
        matplotlib.use('Agg')
        import matplotlib.pyplot as plt
    except ImportError:
        print('CSV and summary generated. Install matplotlib and rerun report for figures.')
        return
    out=ROOT/'figures'; out.mkdir(exist_ok=True)
    max_p=max(r['threads'] for r in rows)
    def pick(workload,s,p):
        return next(r for r in rows if r['workload']==workload and r['strategy']==s and r['threads']==p)
    def save(fig,name):
        fig.tight_layout(); fig.savefig(out/f'{name}.png',dpi=180,bbox_inches='tight'); plt.close(fig)
    for w,label in [('cal_high','Uniform'),('cal_skew80','80% heavy hitter')]:
        fig,ax=plt.subplots(figsize=(7.8,4.5))
        for s in STRATEGIES:
            d=sorted([r for r in rows if r['workload']==w and r['strategy']==s],key=lambda r:r['threads'])
            if s in SEQ: ax.axhline(d[0]['throughput_mrows_s'],ls='--',label=s)
            else: ax.plot([r['threads'] for r in d],[r['throughput_mrows_s'] for r in d],marker='o',label=s)
        ax.set(xlabel='Rayon workers',ylabel='Million records/s',title=f'Thread scaling: 1M rows, 50K groups, {label}')
        ax.set_xticks(sorted({r['threads'] for r in rows})); ax.legend(fontsize=8); ax.grid(alpha=.25)
        save(fig,f'threads_{w}')
    for name,workloads,xlabel,title in [
        ('skew',['cal_high','cal_skew20','cal_skew50','cal_skew80'],'Hot-key frequency (%) (0 = uniform)','Skew sweep: 1M rows, 50K groups'),
        ('size',['cal_small','cal_medium','cal_low'],'Rows','Dataset size sweep: 32 groups, uniform'),
        ('cardinality',['cal_low','cal_high'],'Distinct groups','Cardinality sweep: 1M rows, uniform')]:
        fig,ax=plt.subplots(figsize=(7.8,4.5))
        for s in STRATEGIES:
            d=[pick(w,s,1 if s in SEQ else max_p) for w in workloads]
            k={'skew':'skew_percent','size':'n','cardinality':'groups'}[name]
            ax.plot([r[k] for r in d],[r['throughput_mrows_s'] for r in d],marker='o',label=s)
        if name in ('size','cardinality'): ax.set_xscale('log')
        ax.set(xlabel=xlabel,ylabel='Million records/s',title=f'{title} (parallel: {max_p} workers)'); ax.legend(fontsize=8); ax.grid(alpha=.25)
        save(fig,name)
    fig,ax=plt.subplots(figsize=(7.8,4.5))
    ax.bar([h['workload'].replace('hold_','') for h in heldout],[h['adaptive_over_oracle'] for h in heldout]); ax.axhline(1,ls='--',color='gray')
    ax.set(ylabel='Adaptive time / best fixed time',title='Held-out selector evaluation'); ax.grid(axis='y',alpha=.25)
    save(fig,'adaptive')
    if (ROOT/'phases.csv').exists():
        d=[r for r in read_csv(ROOT/'phases.csv') if int(r['threads'])==max_p]
        fig,ax=plt.subplots(figsize=(7.8,4.5)); names=[r['workload'].replace('cal_','') for r in d]
        a=[float(r['aggregation_ms']) for r in d]; b=[float(r['merging_ms']) for r in d]
        ax.bar(names,a,label='Local build'); ax.bar(names,b,bottom=a,label='Merge')
        ax.set(ylabel='Phase median (ms)',title=f'Explicit-chunk hash aggregation: {max_p} workers'); ax.legend(); ax.grid(axis='y',alpha=.25)
        save(fig,'phases')
    print(f'Figures saved in {out}')


def main():
    if len(sys.argv)!=2 or sys.argv[1] not in ('calibrate','report'):
        raise SystemExit('Usage: python3 scripts/analyze.py calibrate|report')
    workloads=read_csv(ROOT/'workloads.csv')
    if len(workloads)!=12 or len({w['workload'] for w in workloads})!=12:
        raise SystemExit('Expected the complete 12-workload manifest; rerun fixed benchmarks.')
    rows=fixed_results(workloads)
    if sys.argv[1]=='calibrate': calibrate(workloads,rows)
    else: report(workloads,rows)

if __name__=='__main__': main()
