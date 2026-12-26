"""Run each source mutation in an owned checkout copy. Require named assertion failures."""
from pathlib import Path
import argparse, hashlib, json, os, re, shutil, subprocess, tempfile, time

ROOT = Path(__file__).resolve().parents[2]
LANE = 'tide/demand.rs'
PUMP = 'stdio_runtime/mod.rs'
SIF = 'external_sif_loader.rs'
ALARM = 'closed_index_raises_one_sif_alarm_without_dispatch'
CARRY = 'reopen_restores_oldest_and_revokes_watch'
WIRE = 'harvest_pump_and_deliver_nine_versions'
EOF = 'stdio_settles_after_last_frame_even_at_eof'
REPLAY = 'replays_tlc_steps_without_inferring_coverage_from_completion'
CASES = {
    'frontier': (LANE, 'if !inputs.frontier_passed {', 'if false {', ALARM),
    'alarm': (LANE, 'self.starvation_alarm_count.saturating_add(1)', 'self.starvation_alarm_count', ALARM),
    'stale': (SIF, 'if !state.tide_sif_lane.owns_flight(result.generation) {', 'if false {', 'same_stamp_needs_a_live_sif_generation'),
    'scope': ('document_refresh.rs', 'state.tide_input_changed(kind);', 'let _ = kind;', 'watcher_events_revoke_sif_provenance_before_the_result'),
    'text': ('document_events.rs', 'state.tide_document_changed(file_id);', 'let _ = file_id;', 'did_change_revokes_pending_apply_without_waiting_again'),
    'watch': ('state.rs', '.store(reopened.generation,', '.store(0,', CARRY),
    'carry': (LANE, 'self.demand.join(disowned.demand);', 'drop(disowned.demand);', CARRY),
    'age': (LANE, '(tick, None) | (None, tick) => tick,', '(tick, None) | (None, tick) => None,', CARRY),
    'tier': ('tide/mod.rs', 'next >= last', 'next <= last', REPLAY),
    'reverse': (SIF, 'frontier_passed: state.workspace_index_pending_file_count == 0,', 'frontier_passed: state.workspace_index_pending_file_count == 0 && !state.tide_republish_lane.has_demand(),', 'sif_does_not_wait_for_its_dependent'),
    'courtesy': (LANE, 'if !inputs.idle && !aged {', 'if !inputs.idle {', CARRY),
    'harvest': (PUMP, 'let mut completed_current_tide = false;', 'let mut completed_current_tide = false; if *in_flight > 0 {return Ok(false);}', WIRE),
    'pop': (PUMP, 'items.pop_front()', 'None', WIRE),
    'apply': (PUMP, 'for output in apply_tide_workspace_republish_item(state, item) {', 'for output in apply_tide_workspace_republish_item(state, item).into_iter().take(0) {', WIRE),
    'final': (PUMP, 'self.final_chunk_seen && self.items.is_empty()', 'self.final_chunk_seen', WIRE),
    'publish': (PUMP, 'write_lsp_response(writer, response)?;', 'if receipt.is_none() { write_lsp_response(writer, response)?; }', WIRE),
    'status': (PUMP, 'lock_coalescer(coalescer).outstanding != 0', 'false', 'status_waits_for_owned_publications'),
}

def sha(data):
    return hashlib.sha256(data).hexdigest()

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('evidence',type=Path)
    ap.add_argument('--only',nargs='+',choices=CASES)
    args=ap.parse_args()
    args.evidence.mkdir(parents=True,exist_ok=True)
    spec=json.loads((ROOT/'tools/tide/cases.json').read_text())['faults']
    spec.update(scope=['watch','input footprint must advance'],text=['edit','pending wave must reopen'])
    assert set(CASES)==set(spec)-{'noTick','noReady'}
    results=[]
    with tempfile.TemporaryDirectory(prefix='omena-tide-source-') as tmp:
        base=Path(tmp)
        src=base/'rust/crates/omena-lsp-server/src'
        files=subprocess.check_output(['git','ls-files','-z','--cached','--others','--exclude-standard','rust','tools/tide','examples','test/_fixtures','contracts','packages/engine','data','shared'],cwd=ROOT).split(b'\0')
        for raw in files:
            if not raw:continue
            name=raw.decode()
            local=ROOT/name
            if not local.is_file():continue
            target=base/name
            target.parent.mkdir(parents=True,exist_ok=True)
            shutil.copy2(local,target)
        inputs=sorted(p for p in src.rglob('*.rs'))
        digest=sha(b''.join(str(p.relative_to(src)).encode()+b'\0'+p.read_bytes() for p in inputs))
        for key in ['baseline',*(args.only or CASES)]:
            label='tide_r7_'
            mutation=None
            if key!='baseline':
                file,old,new,test=CASES[key]
                path=src/file
                label+=test
                initial=path.read_text()
                if initial.count(old)!=1:raise ValueError((key,'mutation anchor',initial.count(old)))
                changed=initial.replace(old,new)
                mutation=sha(changed.encode())
                path.write_text(changed)
            start=time.monotonic()
            cmd=['cargo','test','--locked','--offline','--manifest-path','rust/Cargo.toml','--all-features','-p','omena-lsp-server','--lib',label,'--','--nocapture']
            with (args.evidence/(key+'.txt')).open('wb') as out:
                try:
                    code=subprocess.run(cmd,cwd=base,stdout=out,stderr=subprocess.STDOUT,timeout=300,env={**os.environ,'CARGO_TARGET_DIR':str(ROOT/'rust/target')}).returncode
                finally:
                    if key!='baseline':path.write_text(initial)
            raw=(args.evidence/(key+'.txt')).read_text()
            ok=(code==0 and 'test result: ok.' in raw and re.search(r'test result: ok\. [1-9]\d* passed;',raw) is not None) if key=='baseline' else (
                code==101 and 'test result: FAILED. 0 passed; 1 failed;' in raw and
                re.search('::'+label+r"' .*panicked at (?:.*[/])?src/(?:stdio_runtime/tests|tests/tide_traces)\.rs:",raw) is not None)
            record=dict(id=key,expected=spec.get(key),probe=label,control=digest,mutation=mutation,exit=code,raw=sha(raw.encode()),seconds=round(time.monotonic()-start,2),ok=ok)
            results.append(record)
            (args.evidence/'results.json').write_text(json.dumps(results,indent=2)+'\n')
            print(key,code,ok,record['seconds'],flush=True)
            if not ok and key=='baseline':break
        if not all(r['ok'] for r in results):raise SystemExit(1)

if __name__=='__main__':main()
