// Two browsers (SEATS=4: four) play a game over WebRTC on this machine (a local relay, nothing outside), with faults
// injected: a reload, a killed browser, racing rewinds, engine traps, wrong hashes. Not in the gate.
//   scripts/web.sh build && timeout 290 node scripts/online-e2e.mjs      (SHOTS=DIR: screenshots; URL=http://127.0.0.1:8080/play/room: a running server)
import { spawn } from 'node:child_process'; import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path'; import os from 'node:os'
const ROOT=path.resolve(import.meta.dirname,'../web'), S=fs.mkdtempSync(path.join(os.tmpdir(),'tcg-online-')), CHROME=process.env.CHROME||'/usr/bin/chromium'
const { createWsRelayServer } = await import(ROOT+'/node_modules/@trystero-p2p/ws-relay/dist/server.mjs')
const relay=createWsRelayServer({port:9871,host:'127.0.0.1',maxMessagesPerSecond:500,maxBurstMessages:1000}); await relay.ready
// The built page served as the Docker image serves it (web/server.mjs, on web/build).
const web=process.env.URL?null:spawn(process.execPath,[ROOT+'/server.mjs'],{env:{...process.env,PORT:'9872',HOST:'127.0.0.1'},stdio:'ignore'})
for(let i=0;i<50&&web;i++){ try{ if((await fetch('http://127.0.0.1:9872/healthz')).ok) break }catch{} await new Promise(r=>setTimeout(r,100)) }
const sleep=ms=>new Promise(r=>setTimeout(r,ms)); let nid=0
const FAULTS=`(()=>{const o=WebAssembly.instantiate; WebAssembly.instantiate=async function(...a){const m=await o.apply(this,a); const ex=m.instance.exports; const w={memory:ex.memory,alloc:ex.alloc,dealloc:ex.dealloc,call(p,l){ const cmd=new TextDecoder().decode(new Uint8Array(ex.memory.buffer,p,Math.min(l,40))); if(window.__panic&&cmd.startsWith('respond')){window.__panic=false;window.__panics=(window.__panics||0)+1;throw new WebAssembly.RuntimeError('unreachable (injected)')} const out=ex.call(p,l); if(window.__corrupt&&cmd.startsWith('answer ')){window.__corrupt--; const n=new DataView(ex.memory.buffer).getUint32(out,true); const b=new Uint8Array(ex.memory.buffer,out+4,n); b[9]=b[9]===48?49:48;} return out}}; return {instance:{exports:w},module:m.module}}; window.onerror=e=>{(window.__errs=window.__errs||[]).push(String(e))}; addEventListener('unhandledrejection',e=>{(window.__errs=window.__errs||[]).push(String(e.reason&&e.reason.stack||e.reason))})})()`
class Page{ constructor(n,port){this.n=n;this.port=port;this.dir=`${S}/prof-${n}-${process.pid}`}
 async launch(){ this.proc=spawn(CHROME,['--headless=new',`--remote-debugging-port=${this.port}`,`--user-data-dir=${this.dir}`,'--no-first-run','--disable-gpu','--no-sandbox','--disable-background-timer-throttling','--host-resolver-rules=MAP * 127.0.0.1','about:blank'],{stdio:'ignore'})
  for(let i=0;i<60;i++){ try{ const l=await (await fetch(`http://127.0.0.1:${this.port}/json`)).json(); const t=l.find(x=>x.type==='page'); this.ws=new WebSocket(t.webSocketDebuggerUrl); await new Promise((a,b)=>{this.ws.onopen=a;this.ws.onerror=b}); break }catch{ await sleep(200)} }
  this.wait=new Map(); this.ws.onmessage=m=>{const d=JSON.parse(m.data); if(d.id){this.wait.get(d.id)?.(d);this.wait.delete(d.id)}}
  await this.cmd('Page.enable'); await this.cmd('Page.addScriptToEvaluateOnNewDocument',{source:FAULTS}) }
 cmd(method,params={}){const id=++nid; this.ws.send(JSON.stringify({id,method,params})); return new Promise(r=>this.wait.set(id,r))}
 async ev(x){const d=await this.cmd('Runtime.evaluate',{expression:x,awaitPromise:true,returnByValue:true}); if(d.result?.exceptionDetails) throw new Error(this.n+': '+(d.result.exceptionDetails.exception?.description||JSON.stringify(d.result.exceptionDetails))); return d.result?.result?.value}
 async go(u){await this.cmd('Page.navigate',{url:u}); await this.until('window.tcg&&!tcg.game.loading',60000,'load')}
 async until(x,ms,what){const t=Date.now(); while(Date.now()-t<ms){ try{ if(await this.ev(`!!(${x})`)) return true }catch{} await sleep(100)} throw new Error(`${this.n}: timeout ${what||x} `+JSON.stringify(await this.info().catch(()=>0)))}
 info(){return this.ev(`({stage:tcg.online.stage,err:tcg.online.error,trouble:tcg.online.trouble,answers:tcg.game.state?.answers,turn:tcg.game.state?.turn,dec:tcg.game.state?.pending?.decider,locked:tcg.game.locked,entries:tcg.online.entries,conn:[...tcg.online.connected].length,members:tcg.online.members.length,uierr:tcg.game.error,errs:window.__errs})`)}
 async shot(f){ if(!process.env.SHOTS) return; const d=await this.cmd('Page.captureScreenshot',{format:'png'}); fs.writeFileSync(path.join(process.env.SHOTS,f),Buffer.from(d.result.data,'base64')) }
 hash(){return this.ev(`tcg.game.debug().hash`)}
 // one random move if it's this player's
 move(){return this.ev(`(()=>{const g=tcg.game,s=g.state; if(!s?.pending||g.locked||g.history) return 0; const o=s.pending.options.filter(x=>x.cat!=='cancel'); const n=o.filter(x=>x.cat!=='pass'&&x.cat!=='mana'); const l=n.length&&Math.random()<.7?n:(o.length?o:s.pending.options); g.respond(l[Math.floor(Math.random()*l.length)].i); return 1})()`)}
 kill(){this.proc.kill('SIGKILL')} }
// URL=…: a server that is already running, with its own relay.
const U=process.env.URL||'http://127.0.0.1:9872/play/room?relay=ws://127.0.0.1:9871'
const A=new Page('A',9881), B=new Page('B',9882); let fails=0
const ok=(c,m)=>{console.log((c?'PASS ':'FAIL ')+m); if(!c)fails++}
async function play(n,ps=[A,B]){ let k=0,idle=0; while(k<n&&idle<200){ let m=0; for(const p of ps){ try{ m+=await p.move()||0 }catch(e){console.log('move error',e.message)} } k+=m; if(m) idle=0; else{idle++; await sleep(40)} if(await A.ev('!tcg.game.state?.pending').catch(()=>0)) break } return k }
async function same(what,ms=20000){ const t=Date.now(); let a,b; while(Date.now()-t<ms){ [a,b]=await Promise.all([A.hash(),B.hash()]).catch(()=>[1,2]); if(a===b) { const ia=await A.info(), ib=await B.info(); if(ia.answers===ib.answers&&!ia.trouble&&!ib.trouble){ ok(true,`${what} (answers ${ia.answers}, turn ${ia.turn}, entries ${ia.entries})`); return } } await sleep(150)} console.log(await A.info(),await B.info()); ok(false,what) }
const main=async()=>{
 await A.launch(); await B.launch(); await A.go(U); await B.go(U)
 await A.ev(`(async()=>{tcg.online.name='Ann'; await tcg.online.create(tcg.game.randomDeck())})()`)
 const room=await A.ev('tcg.online.roomId'); await A.ev('tcg.ui.online=true'); await sleep(500); await A.shot('lobby.png'); await A.ev('tcg.ui.online=false'); console.log('room',room, await A.info())
 await B.ev(`(async()=>{tcg.online.name='Bob'; await tcg.online.join('${room}',tcg.game.randomDeck())})()`)
 await A.until('tcg.online.members.length===2&&!tcg.online.blocked',30000,'two members'); ok(true,'both in the room over WebRTC')
 await A.ev('tcg.online.start()'); await A.until("tcg.online.stage==='playing'",10000); await B.until("tcg.online.stage==='playing'",10000); ok(true,'game started on both')
 await same('same state at the start')
 const leak=await A.ev(`(()=>{const s=tcg.game.state,o=1-tcg.game.remote.seat; return s.players[o].hand.filter(c=>c.name).length})()`); ok(leak===0,'the opponents hand is not in the state')
 const wait=[await A.info(),await B.info()]; ok(wait.filter(x=>!x.locked).length===1,'exactly one page may answer')
 await A.shot('start.png'); console.log('moves',await play(60)); await A.shot('board.png'); await A.ev('tcg.ui.online=true'); await sleep(400); await A.shot('room.png'); await A.ev('tcg.ui.online=false'); await same('after 60 random moves')
 // reload mid-game
 await B.cmd('Page.reload'); await sleep(500); await B.until('window.tcg&&!tcg.game.loading',60000); await B.ev(`(async()=>{await tcg.online.join('${room}','')})()`); await B.until("tcg.online.stage==='playing'",20000)
 await same('B reloaded and rejoined'); ok((await B.ev('tcg.game.remote.playing'))===true,'B kept its seat')
 console.log('moves',await play(30)); await same('after 30 more')
 // one peer killed while the other plays on as far as it can, then comes back
 B.kill(); await sleep(1500); const solo=await play(5,[A]).catch(()=>0); console.log('A alone made',solo,'moves'); await B.launch(); await B.go(U+'#room='+room); await B.ev(`(async()=>{await tcg.online.join('${room}','')})()`); await B.until("tcg.online.stage==='playing'",30000)
 await same('B was killed (SIGKILL) and came back'); await A.until('tcg.online.connected.size===1',40000,'A sees B again'); ok(true,'A sees B connected again')
 console.log('moves',await play(30)); await same('after 30 more')
 // racing rewinds and answers
 for(let i=0;i<5;i++){ await Promise.all([A.ev('tcg.game.undo()'),B.ev('tcg.game.undo()'),A.move(),B.move()].map(p=>p.catch(e=>console.log(e.message)))); await sleep(120)}
 await same('racing undos and answers from both sides'); console.log('moves',await play(20)); await same('playing on after the rewinds')
 // history mode while the other plays
 for(let i=0;i<80;i++){ if(await B.ev('!tcg.game.locked&&!!tcg.game.state?.pending')) break; await A.move(); await sleep(60) }
 await A.ev('tcg.game.enterHistory()'); const hm=await play(3,[B]); await sleep(500); await A.ev('tcg.game.exitHistory()'); ok(hm>0,'(B moved '+hm+' times meanwhile)'); await same('A was in history mode while B played')
 // an engine trap on one's own answer: not sent, engine rebuilt
 for(const [p,n] of [[A,'A'],[B,'B']]){ const e0=(await p.info()).entries; await p.ev('window.__panic=true'); for(let i=0;i<60&&await p.ev('window.__panic');i++){ await A.move().catch(()=>{}); await B.move().catch(()=>{}); await sleep(50)} ok((await p.ev('window.__panics||0'))>=1,n+': engine trapped on its own answer'); await sleep(2500); await same(n+': rebuilt from the history') }
 console.log('moves',await play(20)); await same('playing on after the traps')
 // a second game in the room
 await A.ev('tcg.online.start()'); await sleep(1500); await same('another game in the same room'); ok((await A.info()).answers<5,'it is a new game')
 console.log('moves',await play(20))
 const feed=async(n)=>{ let k=0; for(let i=0;i<400&&k<n;i++){ k+=(await B.move().catch(()=>0))||0; if(!(await A.info()).trouble) await A.move().catch(()=>0); await sleep(40) } return k }
 await A.ev('window.__corrupt=1'); ok(await feed(8)>3,'B moved'); await sleep(3000); ok(await A.ev('window.__corrupt===0'),'(the wrong hash was seen)'); await same('one wrong hash: healed by rebuilding')
 await A.ev('window.__corrupt=1000000'); await feed(4); await sleep(4000); const tr=await A.info(); console.log('lasting desync ->',tr.trouble); ok(/differ/.test(tr.trouble),'a lasting desync is shown')
 await A.ev('window.__corrupt=0'); await A.ev('tcg.online.rewindBy(2)'); await sleep(1500); await same('after the rewind, both agree'); const ee=(await A.info()).entries; console.log('moves',await play(30)); ok((await A.info()).entries>ee+5,'and play on'); await same('end')
 console.log('errors',(await A.info()).errs,(await B.info()).errs, 'ui',(await A.info()).uierr,(await B.info()).uierr)
}
// SEATS=4: four browsers in one room (multiplayer.md section 1): four seats in join order, the
// leader alone starts, all four engines stay identical through random play from every seat, one
// page answers at a time, no page sees another's hand, and a player who chooses to watch has no seat.
const C=new Page('C',9883), D=new Page('D',9884)
async function sameAll(ps,what,ms=30000){ const t=Date.now(); while(Date.now()-t<ms){ const hs=await Promise.all(ps.map(p=>p.hash().catch(()=>Math.random()))); const is=await Promise.all(ps.map(p=>p.info().catch(()=>({})))); if(hs.every(h=>h===hs[0])&&is.every(i=>i.answers===is[0].answers&&!i.trouble)){ ok(true,`${what} (answers ${is[0].answers}, turn ${is[0].turn})`); return } await sleep(200)} console.log(...await Promise.all(ps.map(p=>p.info().catch(()=>0)))); ok(false,what) }
const four=async()=>{
 const ps=[A,B,C,D]
 for(const p of ps){ await p.launch(); await p.go(U) }
 await A.ev(`(async()=>{tcg.online.name='Ann'; await tcg.online.create(tcg.game.randomDeck())})()`)
 const room=await A.ev('tcg.online.roomId')
 for(const [p,n] of [[B,'Bob'],[C,'Cat'],[D,'Dan']]){ await p.ev(`(async()=>{tcg.online.name='${n}'; await tcg.online.join('${room}',tcg.game.randomDeck())})()`); await sleep(300) }
 await A.until('tcg.online.players.length===4&&!tcg.online.blocked',60000,'four players'); ok(true,'four players in the room over WebRTC')
 ok((await A.ev('tcg.online.leader===tcg.online.me'))===true,'the first to join leads')
 await B.ev('tcg.online.start()'); await sleep(1500); ok((await B.info()).stage==='lobby','a player who doesn\'t lead can\'t start')
 // D watches: three seats; then plays again: four.
 await D.ev('tcg.online.setWatch(true)'); await A.until('tcg.online.players.length===3',20000,'D watches'); ok(true,'a player who watches has no seat')
 await D.ev('tcg.online.setWatch(false)'); await A.until('tcg.online.players.length===4',20000,'D plays'); ok(true,'and takes one again')
 await A.ev('tcg.online.start()'); for(const p of ps) await p.until("tcg.online.stage==='playing'",20000,'playing')
 ok((await A.ev('tcg.game.state.players.length'))===4,'four players on the board')
 const seats=await Promise.all(ps.map(p=>p.ev('tcg.game.remote.seat'))); ok(new Set(seats).size===4,'each page has its own seat: '+seats.join(','))
 await sameAll(ps,'all four the same at the start')
 for(const p of ps){ const leak=await p.ev(`(()=>{const s=tcg.game.state,me=tcg.game.remote.seat; return s.players.filter((_,i)=>i!==me).reduce((n,q)=>n+q.hand.filter(c=>c.name).length,0)})()`); ok(leak===0,p.n+' sees no other hand') }
 const open=(await Promise.all(ps.map(p=>p.info()))).filter(x=>!x.locked).length; ok(open===1,'exactly one page may answer')
 console.log('moves',await play(120,ps)); await sameAll(ps,'after 120 random moves from every seat')
 await A.shot('four.png')
 console.log('errors',...await Promise.all(ps.map(async p=>(await p.info()).errs)))
}
const to=setTimeout(()=>{console.log('TIMEOUT');for(const p of [A,B,C,D]) p.proc?.kill();process.exit(2)},230000)
try{ await (process.env.SEATS==='4'?four():main()) }catch(e){ console.log('ERROR',e.message); fails++ } finally { clearTimeout(to);for(const p of [A,B,C,D]) p.proc?.kill(); web?.kill(); if(process.env.SHOTS) console.log('shots in',process.env.SHOTS); await sleep(800); fs.rmSync(S,{recursive:true,force:true}); console.log(fails?`${fails} FAILED`:'ALL PASS'); process.exit(fails?1:0) }
