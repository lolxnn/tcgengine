// Two browsers (SEATS=4: four) play a game over WebRTC on this machine (a local relay, nothing outside), with faults
// injected: a reload, a killed browser, racing rewinds, engine traps, wrong hashes. Not in the gate.
//   scripts/web.sh build && timeout 290 node scripts/online-e2e.mjs      (SHOTS=DIR: screenshots; URL=http://127.0.0.1:8080/play/room: a running server)
// The network paths (arch: web.online.rooms): the browsers are on one machine, so they connect on its own addresses unless told
// otherwise. ICE=relay: the same game with every connection through a TURN server here (coturn: below), the only path two
// symmetric NATs leave. ICE=none: TURN only and no TURN server, so no path at all: both
// pages must say why no one joins.
import { spawn, spawnSync } from 'node:child_process'; import http from 'node:http'; import fs from 'node:fs'; import path from 'node:path'; import os from 'node:os'
const ROOT=path.resolve(import.meta.dirname,'../web'), S=fs.mkdtempSync(path.join(os.tmpdir(),'tcg-online-')), CHROME=process.env.CHROME||'/usr/bin/chromium'
const ICE=process.env.ICE||'', TURN_PORT=9873, TURN_SECRET='e2e-'+process.pid
// The connection log of this run (arch: web.online.server): the server's pings and coturn's sessions, read back by scripts/net-usage.py.
const NETLOG=path.join(S,'netlog'); fs.mkdirSync(NETLOG,{mode:0o777}); fs.chmodSync(NETLOG,0o777)
if(!['','relay','none'].includes(ICE)){ console.log('ICE is relay or none'); process.exit(2) }
const { createWsRelayServer } = await import(ROOT+'/node_modules/@trystero-p2p/ws-relay/dist/server.mjs')
const relay=createWsRelayServer({port:9871,host:'127.0.0.1',maxMessagesPerSecond:500,maxBurstMessages:1000}); await relay.ready
// coturn on 127.0.0.1 only, with the server's time-limited credentials (/api/ice); it relays between loopback addresses here.
// `turnserver` on PATH (or TURNSERVER=path), else the image compose.yaml runs, under podman or docker (host network).
const TURN_IMAGE='docker.io/coturn/coturn:4.19.2-alpine', TURN_NAME='tcg-e2e-turn-'+process.pid, which=b=>spawnSync('which',[b]).stdout.toString().trim()
let turnEngine=''
function startTurn(){ const bin=process.env.TURNSERVER||which('turnserver'); turnEngine=bin?'':['podman','docker'].find(which)||''
 if(!bin&&!turnEngine){ console.log('ICE=relay needs coturn: `turnserver` on PATH, TURNSERVER=path, or podman/docker for '+TURN_IMAGE); process.exit(2) }
 // Its sessions (-v) in the connection log, as compose.yaml has it; TURN_LOG=1: on this terminal instead.
 const args=['-n','-v','--listening-ip=127.0.0.1','--relay-ip=127.0.0.1',`--listening-port=${TURN_PORT}`,'--min-port=49160','--max-port=49260','--use-auth-secret',`--static-auth-secret=${TURN_SECRET}`,'--realm=tcg','--allow-loopback-peers','--no-tls','--no-tcp-relay','--user-quota=12','--max-bps=100000',process.env.TURN_LOG?'--log-file=stdout':`--log-file=${bin?NETLOG:'/netlog'}/turn.log`,...(process.env.TURN_ARGS?.split(' ').filter(Boolean)??[])]
 const io={stdio:process.env.TURN_LOG?'inherit':'ignore'}
 if(bin) return spawn(bin,args,io)
 if(spawnSync(turnEngine,['image','exists',TURN_IMAGE]).status!==0) spawnSync(turnEngine,['pull','-q',TURN_IMAGE],{stdio:'inherit',timeout:120000})
 return spawn(turnEngine,['run','--rm','--network=host','--name='+TURN_NAME,'-v',`${NETLOG}:/netlog:Z`,TURN_IMAGE,...args],io) }
const turn=ICE==='relay'&&!process.env.URL?startTurn():null
if(turn) await new Promise(r=>setTimeout(r,turnEngine?3000:800))
// The built page served as the Docker image serves it (web/server.mjs, on web/build); TURN offered only for ICE=relay.
const web=process.env.URL?null:spawn(process.execPath,[ROOT+'/server.mjs'],{env:{...process.env,PORT:'9872',HOST:'127.0.0.1',TURN_URLS:turn?`turn:127.0.0.1:${TURN_PORT}`:'',TURN_SECRET:turn?TURN_SECRET:'',TURN_USERNAME:'',TURN_CREDENTIAL:'',NET_LOG_DIR:NETLOG},stdio:'ignore'})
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
const U=(process.env.URL||'http://127.0.0.1:9872/play/room?relay=ws://127.0.0.1:9871')+(ICE?(process.env.URL?.includes('?')||!process.env.URL?'&':'?')+'ice=relay':'')
const A=new Page('A',9881), B=new Page('B',9882); let fails=0
const ok=(c,m)=>{console.log((c?'PASS ':'FAIL ')+m); if(!c)fails++}
// How every page reaches its peers (the lobby shows it): through TURN for ICE=relay, else directly.
async function routes(ps){ for(const p of ps) await p.until('tcg.online.net?.peers.length>='+(ps.length-1)+'&&tcg.online.net.peers.every(x=>x.route)',20000,'routes known')
 const want=ICE==='relay'?'turn':'direct'; const all=await Promise.all(ps.map(p=>p.ev('tcg.online.net.peers.map(x=>x.route+"/"+x.protocol+" "+x.pair+(x.rtt!==undefined?" "+x.rtt+"ms":""))')))
 ok(all.flat().every(r=>r.startsWith(want+'/')),`every connection ${want==='turn'?'through the TURN server':'direct'}: `+all.map((r,i)=>ps[i].n+' '+r.join(',')).join('; ')) }
// ICE=none: the room's two pages find each other through the relay but have no path for their data. Each must say so, and
// that no TURN server was offered; neither may count the other as present.
async function blocked(){
 await A.launch(); await B.launch(); await A.go(U); await B.go(U)
 await A.ev(`(async()=>{tcg.online.name='Ann'; await tcg.online.create(tcg.game.randomDeck())})()`)
 const room=await A.ev('tcg.online.roomId'); await B.ev(`(async()=>{tcg.online.name='Bob'; await tcg.online.join('${room}',tcg.game.randomDeck())})()`)
 const t=Date.now(); for(const p of [A,B]) await p.until("tcg.online.unreachable==='no-turn'",90000,'the failure shown'); ok(true,`both pages say why no one joins (${Math.round((Date.now()-t)/1000)} s)`)
 await A.ev('tcg.ui.online=true'); await sleep(400); await A.shot('unreachable.png')
 ok((await A.ev('!!document.querySelector("#online-unreachable")'))===true,'the lobby shows it')
 ok((await A.ev('tcg.online.present.length'))===1&&(await B.ev('tcg.online.present.length'))===1,'neither counts the other as present')
}
// The connection log says what the pages saw: n browsers, all direct, through TURN (each TURN session a browser that pinged),
// or none connected. (A page pings at most every 10 s, so its last change can come up to 10 s after the game.)
async function usage(n){ const want=ICE==='none'?'never connected':ICE==='relay'?'through TURN':'all direct'; let out='', get
 for(let t=Date.now();Date.now()-t<15000;await sleep(1000)){ out=spawnSync('python3',['-I',path.join(import.meta.dirname,'net-usage.py'),NETLOG,'--days','1']).stdout.toString()
  get=k=>Number(new RegExp(k+':\\s+(\\d+)').exec(out)?.[1]??-1); if(get(want)===n) break }
 console.log(out.trim()); ok(get(want)===n,`the log: ${n} browsers, ${want}`)
 if(ICE==='relay'){ ok(/TURN: [1-9]\d* sessions/.test(out),"the log has coturn's sessions"); ok(!/ ! /.test(out),'every TURN session is a browser that pinged') } }
async function play(n,ps=[A,B]){ let k=0,idle=0; while(k<n&&idle<200){ let m=0; for(const p of ps){ try{ m+=await p.move()||0 }catch(e){console.log('move error',e.message)} } k+=m; if(m) idle=0; else{idle++; await sleep(40)} if(await A.ev('!tcg.game.state?.pending').catch(()=>0)) break } return k }
async function same(what,ms=20000){ const t=Date.now(); let a,b; while(Date.now()-t<ms){ [a,b]=await Promise.all([A.hash(),B.hash()]).catch(()=>[1,2]); if(a===b) { const ia=await A.info(), ib=await B.info(); if(ia.answers===ib.answers&&!ia.trouble&&!ib.trouble){ ok(true,`${what} (answers ${ia.answers}, turn ${ia.turn}, entries ${ia.entries})`); return } } await sleep(150)} console.log(await A.info(),await B.info()); ok(false,what) }
const main=async()=>{
 await A.launch(); await B.launch(); await A.go(U); await B.go(U)
 await A.ev(`(async()=>{tcg.online.name='Ann'; await tcg.online.create(tcg.game.randomDeck())})()`)
 const room=await A.ev('tcg.online.roomId'); await A.ev('tcg.ui.online=true'); await sleep(500); await A.shot('lobby.png'); await A.ev('tcg.ui.online=false'); console.log('room',room, await A.info())
 await B.ev(`(async()=>{tcg.online.name='Bob'; await tcg.online.join('${room}',tcg.game.randomDeck())})()`)
 await A.until('tcg.online.members.length===2&&!tcg.online.blocked',30000,'two members'); ok(true,'both in the room over WebRTC')
 await routes([A,B])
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
 // signed streams (netcode review 6): a killed browser comes back with every record it had sent, so nobody takes it for a forger
 await sleep(1500); ok(!(await A.ev('tcg.online.forgery'))&&!(await B.ev('tcg.online.forgery')),'nobody taken for a forger after the kill')
 console.log('moves',await play(30)); await same('after 30 more')
 // racing rewinds and answers
 for(let i=0;i<5;i++){ await Promise.all([A.ev('tcg.game.undo()'),B.ev('tcg.game.undo()'),A.move(),B.move()].map(p=>p.catch(e=>console.log(e.message)))); await sleep(120)}
 await same('racing undos and answers from both sides'); console.log('moves',await play(20)); await same('playing on after the rewinds')
 // history mode while the other plays
 for(let i=0;i<80;i++){ if(await B.ev('!tcg.game.locked&&!!tcg.game.state?.pending')) break; await A.move(); await sleep(60) }
 await A.ev('tcg.game.enterHistory()'); const hm=await play(3,[B]); await sleep(500); await A.ev('tcg.game.exitHistory()'); ok(hm>0,'(B moved '+hm+' times meanwhile)'); await same('A was in history mode while B played')
 // an engine trap on one's own answer: not sent, engine rebuilt
 // (the trap is armed once that page decides: armed on the other's turn, 3 s could pass without it answering)
 for(const [p,n] of [[A,'A'],[B,'B']]){ for(let i=0;i<120&&!(await p.ev('!!tcg.game.state?.pending&&!tcg.game.locked'));i++){ await A.move().catch(()=>{}); await B.move().catch(()=>{}); await sleep(50)} await p.ev('window.__panic=true'); for(let i=0;i<60&&await p.ev('window.__panic');i++){ await A.move().catch(()=>{}); await B.move().catch(()=>{}); await sleep(50)} ok((await p.ev('window.__panics||0'))>=1,n+': engine trapped on its own answer'); await sleep(2500); await same(n+': rebuilt from the history') }
 console.log('moves',await play(20)); await same('playing on after the traps')
 // a second game in the room
 await A.ev('tcg.online.start()'); await sleep(1500); await same('another game in the same room'); ok((await A.info()).answers<5,'it is a new game')
 console.log('moves',await play(20))
 const feed=async(n)=>{ let k=0; for(let i=0;i<400&&k<n;i++){ k+=(await B.move().catch(()=>0))||0; if(!(await A.info()).trouble) await A.move().catch(()=>0); await sleep(40) } return k }
 await A.ev('window.__corrupt=1'); ok(await feed(8)>3,'B moved'); await sleep(3000); ok(await A.ev('window.__corrupt===0'),'(the wrong hash was seen)'); await same('one wrong hash: healed by rebuilding')
 await A.ev('window.__corrupt=1000000'); await feed(4); await sleep(4000); const tr=await A.info(); console.log('lasting desync ->',tr.trouble); ok(/differ/.test(tr.trouble),'a lasting desync is shown')
 // the board is locked meanwhile (netcode review 2): an answer would run the engine ahead of the history
 ok(await A.ev("tcg.game.held==='trouble'&&tcg.game.locked"),'the board is locked while out of step'); const e1=(await A.info()).entries; await A.move().catch(()=>{}); await sleep(400); ok((await A.info()).entries===e1,'no answer is taken while out of step')
 await A.ev('window.__corrupt=0'); await A.ev('tcg.online.rewindBy(2)'); await sleep(1500); await same('after the rewind, both agree'); const ee=(await A.info()).entries; console.log('moves',await play(30)); ok((await A.info()).entries>ee+5,'and play on'); await same('end')
 console.log('errors',(await A.info()).errs,(await B.info()).errs, 'ui',(await A.info()).uierr,(await B.info()).uierr)
}
// SEATS=4: four browsers in one room (arch: web.online.rooms): four seats in join order, the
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
 await routes(ps)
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
try{ await (ICE==='none'?blocked():process.env.SEATS==='4'?four():main()); if(!process.env.URL) await usage(process.env.SEATS==='4'&&ICE!=='none'?4:2) }catch(e){ console.log('ERROR',e.message); fails++ } finally { clearTimeout(to);for(const p of [A,B,C,D]) p.proc?.kill(); web?.kill(); turn?.kill(); if(turn&&turnEngine) spawnSync(turnEngine,['rm','-f',TURN_NAME]); if(process.env.SHOTS) console.log('shots in',process.env.SHOTS); await sleep(800); if(process.env.KEEP) console.log("kept",S); else fs.rmSync(S,{recursive:true,force:true}); console.log(fails?`${fails} FAILED`:'ALL PASS'); process.exit(fails?1:0) }
