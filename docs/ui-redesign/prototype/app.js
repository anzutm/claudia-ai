"use strict";
const $ = selector => document.querySelector(selector);
const all = selector => [...document.querySelectorAll(selector)];
const paths = {
  linux:"M4 4v16M20 4v16M9 2v8m6-8v8M9 14v8m6-8v8M7 12h10",
  sound:"M3 9h4l5-4v14l-5-4H3z M16 8q4 4 0 8m3-11q7 7 0 14",
  wifi:"M2 8Q12-1 22 8M5.5 12Q12 6 18.5 12M9 16q3-3 6 0m-3 3v.5",
  battery:"M4 6h13q2 0 2 2v8q0 2-2 2H4q-2 0-2-2V8q0-2 2-2zM22 10v4M5 9v6m3-6v6m3-6v6m3-6v6",
  side:"M5 4h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V6q0-2 2-2ZM9 4v16",
  stars:"M10 3Q10.8 11.2 18 12Q10.8 12.8 10 21Q9.2 12.8 2 12Q9.2 11.2 10 3ZM19 2v6m-3-3h6",
  monitor:"M5 4h14q2 0 2 2v9q0 2-2 2H5q-2 0-2-2V6q0-2 2-2ZM12 17v4m-4 0h8",
  search:"M17.5 10.5a7 7 0 1 1-14 0 7 7 0 1 1 14 0ZM16 16l5 5",
  minus:"M5 12h14",more:"M5 12h.4M12 12h.4M19 12h.4",plus:"M12 4v16M4 12h16",
  send:"M12 20V4m-7 7 7-7 7 7",down:"M12 4v16m-7-7 7 7 7-7",x:"M6 6l12 12M6 18 18 6",
  expand:"M9 4H4v5M15 4h5v5M4 15v5h5m6 0h5v-5",
  tune:"M3 6h5m4 0h9M8 4v4m-5 4h11m4 0h3m-7-2v4M3 18h6m4 0h8M9 16v4",
  moon:"M20 15A9 9 0 0 1 9 3a9 9 0 1 0 11 12Z",
  sun:"M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0ZM12 1v2m0 18v2M1 12h2m18 0h2M4 4l1.5 1.5m13 13L20 20M4 20l1.5-1.5m13-13L20 4",
  bell:"M4 17h16l-2-4V9a6 6 0 0 0-12 0v4ZM10 20q2 2 4 0",
  reset:"M3 4v6h6M3 10a9 9 0 1 1 2 8",
  checks:"M2 12l5 5 9-10M11 15l2 2 9-10",reply:"M10 6l-7 6 7 6v-4q8 0 11 5-1-10-11-10Z",
  chat:"M5 4h14q2 0 2 2v10q0 2-2 2h-9l-6 3v-4q-1 0-1-2V6q0-2 2-2Z",
  clock:"M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM12 7v5l3 2",
  clipboard:"M9 5H5v16h14V5h-4M9 3h6v4H9zM9 12h6m-6 4h4",
  image:"M3 5h18v14H3zM3 16l5-5 5 5 3-3 5 5M15 9h1",
  alert:"M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM12 7v6m0 3v.2",
  music:"M9 17V6l11-3v12M9 17a3.5 3 0 1 1-7 0 3.5 3 0 1 1 7 0Zm11-2a3.5 3 0 1 1-7 0 3.5 3 0 1 1 7 0Z",
  check:"M4 12l5 5L20 6",
};
function icon(name) {
  return '<svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="'+
    (name==="more"?3.2:1.7)+'" stroke-linecap="round" stroke-linejoin="round"><path d="'+paths[name]+'"/></svg>';
}
all("[data-icon]").forEach(el => {
  el.innerHTML = icon(el.dataset.icon);
  if (el.title) el.setAttribute("aria-label", el.title);
});
function el(tag, cls, text) {
  const node = document.createElement(tag);
  node.className = cls;
  if (text != null) node.textContent = text;
  return node;
}
function button(text, handler, cls="secondary", glyph) {
  const b = el("button",cls,text);
  b.type = "button";
  if (glyph) b.insertAdjacentHTML("afterbegin",icon(glyph));
  b.onclick = handler;
  return b;
}
function symbol(name) {
  const i = el("i","");
  i.innerHTML = icon(name);
  return i;
}

// Static alpine desktop. Draw once per size/palette, never on an animation loop.
function landscape(bright) {
  const canvas = $("#wallpaper");
  const ctx = canvas.getContext("2d");
  const w = canvas.width = Math.min(innerWidth*1.5,2560);
  const h = canvas.height = Math.round(w*innerHeight/innerWidth);
  let seed = 845;
  const rand = () => (seed=seed*16807%2147483647)/2147483647;
  function wash(y,end,colors) {
    const g=ctx.createLinearGradient(0,y,0,end);
    colors.forEach((c,i)=>g.addColorStop(i/(colors.length-1),c));
    ctx.fillStyle=g;
    ctx.fillRect(0,y,w,end-y);
  }
  const water=Math.round(h*.685);
  wash(0,water,bright?["#78b4d7","#b5dcee","#fdf3db"]:["#0e1d33","#294766","#657995","#edb49e"]);
  if (!bright) for(let i=0;i<400;i++) {
    ctx.fillStyle="rgba(217,235,255,"+rand()*.63+")";
    const r=rand()*1.9;
    ctx.fillRect(rand()*w,rand()*h*.45,r,r);
  }
  const x=w*.186, y=h*.268, r=Math.min(w,h)*.048;
  const glow=ctx.createRadialGradient(x,y,0,x,y,r*6);
  glow.addColorStop(0,"#fff3d75a");glow.addColorStop(1,"#ffecd400");
  ctx.fillStyle=glow;ctx.fillRect(0,0,w,water);
  ctx.beginPath();ctx.arc(x,y,r,0,Math.PI*2);ctx.fillStyle=bright?"#fffdf2":"#faebd7";ctx.fill();
  function ridge(points,color,rough,trees=0) {
    ctx.fillStyle=color;
    function segment(a,b,c,d) {
      if(c-a<2) { ctx.lineTo(c,d); return; }
      const mid=(a+c)/2, peak=(b+d)/2+(rand()-.5)*rough*Math.pow(c-a,.81);
      segment(a,b,mid,peak); segment(mid,peak,c,d);
    }
    const p=points.map(([a,b])=>[a*w,b*h]);
    ctx.beginPath();ctx.moveTo(0,h);
    ctx.lineTo(...p[0]);
    for(let i=1;i<p.length;i++) segment(...p[i-1],...p[i]);
    ctx.lineTo(w,h);ctx.fill();
    if(!trees)return;
    for(let i=1;i<p.length;i++){
      const [a,b]=p[i-1], [c,d]=p[i];
      for(let t=a;t<c;t+=1+rand()*trees*h*.15) {
        const base=b+(d-b)*(t-a)/(c-a)+.018*h;
        const height=trees*h*(.27+.82*rand());
        ctx.beginPath();ctx.moveTo(t,base-height);
        for(let k=1;k<=10;k++){
          const l=height*k/10, m=l*(.09+rand()*.1);
          ctx.lineTo(t-m,base-height+l);ctx.lineTo(t-m*.44,base-height+l*.92);
        }
        for(let k=10;k>=1;k--){
          const l=height*k/10, m=l*(.09+rand()*.1);
          ctx.lineTo(t+m,base-height+l);ctx.lineTo(t+m*.42,base-height+l*.92);
        }
        ctx.fill();
      }
    }
  }
  ridge([[0,.46],[.11,.41],[.16,.46],[.255,.36],[.36,.48],[.45,.415],[.6,.5],[.74,.35],[.83,.4],[.9,.32],[1,.44]],bright?"#91b1c0":"#596b86",.46);
  ridge([[0,.38],[.08,.48],[.21,.555],[.32,.465],[.56,.59],[.72,.48],[.83,.52],[1,.36]],bright?"#719bae":"#394e6b",.34);
  ridge([[0,.48],[.18,.578],[.44,.637],[.59,.61],[.8,.575],[1,.455]],bright?"#537d93":"#263e5a",.22,.032);
  wash(.52*h,water,["#e2e6ef00",bright?"#f4f9f6b3":"#b0bac877"]);
  ridge([[0,.54],[.12,.62],[.27,.672],[.53,.7],[.71,.656],[.9,.58],[1,.54]],bright?"#426879":"#172d46",.087,.047);
  wash(water,h,bright?["#c8e1e5","#558aa9"]:["#73849b","#304b65","#12253d"]);
  for(let i=0;i<3000;i++){
    const a=rand(),b=rand();
    ctx.fillStyle=Math.abs(a-.186)<.028*rand()+.003?"#ffe1be73":i%2?"#fdf6ed15":"#18263d22";
    ctx.fillRect(a*w,water+b*(h-water),w*.033*rand(),1+rand()*b*2);
  }
  ridge([[0,.665],[.09,.725],[.23,.79],[.39,.84],[.55,.9],[.7,.755],[.85,.708],[1,.61]],bright?"#325669":"#102236",.06,.067);
  ridge([[0,.78],[.13,.89],[.4,1.06],[.82,.88],[1,.79]],bright?"#203f51":"#091623",.08,.16);
  const pixels=ctx.getImageData(0,0,w,h);
  for(let j=0;j<pixels.data.length;j+=4){
    const noise=(rand()-.5)*6;
    for(let k=0;k<3;k++)pixels.data[j+k]+=noise;
  }
  ctx.putImageData(pixels,0,0);
}

// A shared, bottom-aligned portrait keeps its anchor during Peek transitions.
const root=$("#anchor"), feed=$("#feed"), draft=$("#draft"), ask=$("#ask");
const panel=$("#sheet"), shade=$("#shade"), controls=$("#controls");
const motionQuery=matchMedia("(prefers-reduced-motion: reduce)");
const colors={neutral:"126,184,244",happy:"245,195,141",smug:"224,182,113",
  thinking:"129,187,255",worried:"173,172,221",annoyed:"232,166,150"};
const portraits={};
let state, emotionTimer, toastTimer, peekTimer, replyTimer, returnTo;
function art(mood, cls) {
  const canvas=el("canvas",cls);
  canvas.width=canvas.height=256;
  const image=new Image();
  image.onload=()=>{
    // Stepped resampling keeps fine hair lines smooth on WebKitGTK.
    let src=image;
    for (const size of [768,384,256]) {
      const dst=size===256?canvas:document.createElement("canvas");
      dst.width=dst.height=size;
      const ctx=dst.getContext("2d");
      ctx.imageSmoothingQuality="high";
      ctx.drawImage(src,0,0,size,size);
      src=dst;
    }
  };
  image.onerror=()=>{
    const ctx=canvas.getContext("2d");
    ctx.font="170px serif";ctx.fillStyle="#efce8c";ctx.fillText("C",62,200);
  };
  image.src="../../../public/avatar/claudia-"+mood+".png";
  return canvas;
}
for(const mood in colors) {
  portraits[mood]=art(mood,mood);
  $("#poses").append(portraits[mood]);
}
function expression(mood, duration=0) {
  clearTimeout(emotionTimer);
  state.emotion=mood;
  for(const name in portraits) portraits[name].classList.toggle("visible",mood===name);
  root.style.setProperty("--tone",state.tint?colors[mood]:"145,151,158");
  $("#emotion").value=mood[0].toUpperCase()+mood.slice(1);
  if(duration) emotionTimer=setTimeout(()=>expression("neutral"),duration);
}
function announce(text) {
  const toast=$("#toast");
  toast.textContent=text;toast.hidden=false;
  clearTimeout(toastTimer);
  toastTimer=setTimeout(()=>toast.hidden=true,1800);
}
const user=(text,at)=>({mine:true,lines:[text],at});
const dia=(lines,at,sticker)=>({lines,at,sticker});
function sessions() {
  return [
    {title:"Late night coding",messages:[
      user("Dia, temenin aku bentar, ya?", "21:04"),
      dia(["Aku di sini, Anzu.","Masih ngulik kode yang tadi?"],"21:04"),
      user("Udah beres. Akhirnya jalan juga!","21:07"),
      dia(["Tuh kan, kamu bisa~","Sekarang istirahat sebentar, ya?"],"21:08","happy")
    ]},
    {title:"Tomorrow’s notes",messages:[
      user("Besok aku mau mulai dari mana, ya?","18:32"),
      dia(["Tadi kamu bilang pengin beresin tampilan catatan dulu. Coba mulai dari bagian yang paling sering kamu pakai. Kalau satu halaman udah nyaman dibaca, sisanya bakal lebih gampang.","Nggak harus kelar semua besok, kok."],"18:33"),
      {...user("Iya deh. Kamu hafal banget kebiasaanku.","18:34"),quote:{by:"Claudia",text:"Nggak harus kelar semua besok, kok."}},
      dia(["Hehe, ketahuan~"],"18:34","smug")
    ]},
    {title:"Focus timer",messages:[
      user("Bantu pasang timer 25 menit, dong.","16:10"),
      {result:"Focus timer started · 25 min",glyph:"clock"},
      dia(["Siap! Aku jaga waktunya.","Kamu fokus aja dulu, ya."],"16:10")
    ]}
  ];
}
const active=()=>state.sessions[state.index];
function time() {
  const minutes=state.clock++;
  return String(Math.floor(minutes/60)%24).padStart(2,"0")+":"+String(minutes%60).padStart(2,"0");
}
function bottom(){ feed.scrollTop=feed.scrollHeight; $("#latest").hidden=true; }
function nearEnd(){return feed.scrollHeight-feed.clientHeight-feed.scrollTop<28}
feed.onscroll=()=>$("#latest").hidden=nearEnd();
$("#latest").onclick=bottom;
function message(item) {
  if(item.kind) return card(item);
  if(item.result) {
    const line=el("div","result",item.result);
    line.prepend(symbol(item.glyph||"check"));
    return line;
  }
  const turn=el("article","turn"+(item.mine?" mine":""));
  turn.lang="id";
  if(item.sticker) {
    const sticker=art(item.sticker,"sticker");
    sticker.setAttribute("role","img");
    sticker.setAttribute("aria-label","Claudia, "+item.sticker);
    turn.append(sticker);
  }
  item.lines.forEach((line,i)=>{
    const bubble=el("div","bubble",line);
    if(!i && item.attachment) {
      const info=el("div","attachment",item.attachment);
      info.prepend(symbol(item.attachment.includes("Clipboard")?"clipboard":"image"));
      bubble.prepend(info);
    }
    if(!i && item.quote){
      const quote=el("blockquote","",item.quote.text);
      quote.prepend(el("b","",item.quote.by));
      bubble.prepend(quote);
    }
    turn.append(bubble);
  });
  const stamp=el("span","stamp",item.at);
  if(item.mine)stamp.prepend(symbol("checks"));
  const reply=button("",()=>{
    state.quote={by:item.mine?"You":"Claudia",text:(item.lines.at(-1)||item.attachment).slice(0,100)};
    extras();draft.focus();
  },"reply","reply");
  reply.setAttribute("aria-label","Reply to "+(item.lines.at(-1)||"attachment"));
  stamp.append(reply);turn.append(stamp);
  return turn;
}
function render(scroll=true) {
  const pos=feed.scrollTop;
  feed.replaceChildren();
  if (!active().messages.length) {
    const empty=el("div","",null);empty.id="empty";
    empty.append(symbol("stars"),el("h2","","Hai, Anzu."),el("p","","Mau cerita apa hari ini?"),
      button("Start a focus session",()=>send("Temani aku fokus 25 menit, ya?"),"secondary","clock"));
    feed.append(empty);
  } else {
    feed.append(el("div","date","Today"),...active().messages.map(message));
  }
  if(state.busy)typing(feed);
  if(scroll)bottom();else feed.scrollTop=pos;
}
function append(item,force=false) {
  const follow=nearEnd()||force;
  active().messages.push(item);
  if($("#scene").value==="Empty")$("#scene").value="Conversation";
  if(item.kind)$("#scene").value=item.kind==="permission"?"Permission":"Error";
  if($("#empty"))render();
  else {
    const node=message(item);
    node.classList.add("arrive");feed.append(node);
  }
  if(follow)bottom();else $("#latest").hidden=false;
}
function typing(where) {
  const dots=el("div","typing");
  dots.setAttribute("aria-label","Claudia is typing");
  dots.append(el("i",""),el("i",""),el("i",""));
  where.append(dots);
}
function card(item) {
  const failure=item.kind==="error";
  const node=el("section","callout"+(failure?" failed":""));
  const head=el("div","line");
  head.append(symbol(failure?"alert":"clipboard"),el("strong","",failure?"Answer interrupted":"Allow clipboard access?"));
  const actions=el("div","actions");
  const replace=(text)=>{
    const result={result:text};
    active().messages[active().messages.indexOf(item)]=result;
    node.replaceWith(message(result));
    $("#scene").value="Conversation";
  };
  if(failure) {
    actions.append(button("Retry answer only",()=>{
      replace("Answer retried · No additional tool call");
      respond(["Udah, timernya tetap jalan.","Nggak aku mulai ulang, kok."],"happy");
    },"secondary","reset"));
  } else {
    actions.append(button("Deny",()=>{replace("Clipboard request declined");expression("neutral")}),
      button("Allow once",()=>{
        replace("Sample text shared once");
        respond(["Intinya, besok jam sembilan ada rapat desain.","Bawa sketsa yang tadi, ya."],"happy");
      },"primary"));
  }
  node.append(head,el("p","",failure?"The timer started, but Claudia couldn’t finish her reply. Retrying won’t start another timer.":"Claudia would send the clipboard text to "+state.provider+" for this reply. This demo uses sample text only."),actions);
  return node;
}
function syncInputs() {
  $("#send").disabled=state.busy||(!draft.value.trim()&&!state.attachment);
  $("#quick button").disabled=state.busy||!ask.value.trim();
  root.classList.toggle("attentive",!state.busy && !!(state.floating?ask:draft).value);
  all(".callout button").forEach(b=>b.disabled=state.busy);
}
function extras() {
  const follow=nearEnd();
  const box=$("#extras");box.replaceChildren();
  for (const key of ["quote","attachment"]) {
    if(!state[key])continue;
    const row=el("div","line");
    const remove=button("",()=>{state[key]=null;extras();draft.focus()},"","x");
    remove.setAttribute("aria-label","Remove "+key);
    row.append(symbol(key==="quote"?"reply":state.attachment.includes("Clipboard")?"clipboard":"image"),
      el("span","",key==="quote"?state.quote.by+" · "+state.quote.text:state.attachment),remove);
    box.append(row);
  }
  resizeDraft();
  if(follow)bottom();
}
function resizeDraft(){
  const follow=nearEnd();
  draft.style.height="auto";
  draft.style.height=draft.scrollHeight+"px";
  syncInputs();
  if(follow)bottom();
}
draft.oninput=resizeDraft;ask.oninput=syncInputs;
draft.onkeydown=e=>{
  if(e.key==="Enter"&&!e.shiftKey&&!e.isComposing) {
    e.preventDefault();$("#composer").requestSubmit();
  }
};
$("#composer").onsubmit=e=>{e.preventDefault();send(draft.value.trim())};
$("#quick").onsubmit=e=>{e.preventDefault();send(ask.value.trim(),true)};
function send(text,quick=false) {
  if(state.busy||(!text&&(quick||!state.attachment)))return;
  const msg=user(text,time());
  if(!active().messages.length) active().title=text.slice(0,28)||"Attachment";
  state.question=text;
  if(quick){ ask.value=""; }
  else {
    msg.attachment=state.attachment;msg.quote=state.quote;
    state.attachment=state.quote=null;draft.value="";extras();draft.focus();
  }
  append(msg,true);
  if(/clipboard|papan klip/i.test(text)&&!msg.attachment) {
    append({kind:"permission"});expression("worried");
    if(quick)peek("review");
  } else if(/error|gagal|retry/i.test(text)){
    append({result:"Focus timer started · 25 min",glyph:"clock"});append({kind:"error"});expression("worried");
    if(quick)peek("review");
  } else if(/timer|fokus|menit/i.test(text)){
    append({result:"Focus timer started · 25 min",glyph:"clock"});
    respond(["Oke, 25 menit mulai sekarang.","Nanti aku ingetin istirahat, ya."],"happy");
  } else if(msg.attachment)respond(["Udah aku lihat contohnya.","Bagian mana yang mau kita bahas?"],"neutral");
  else if(/capek|sedih|pusing|lelah/i.test(text))respond(["Sini, cerita pelan-pelan.","Aku dengerin, kok."],"worried");
  else if(/begadang|semalaman/i.test(text))respond(["Eh, jangan begadang lagi dong.","Besok kamu yang susah bangun…"],"annoyed");
  else if(/wkwk|haha|jago|lucu|bercanda/i.test(text))respond(["Hehe, baru sadar?","Kan aku yang nemenin dari tadi~"],"smug");
  else if(/makasih|terima kasih|berhasil|senang|bagus/i.test(text))respond(["Hehe, sama-sama!","Aku juga senang bisa nemenin kamu."],"happy");
  else if(/lagu|musik/i.test(text))respond(["Gimana kalau piano pelan aja?","Biar nggak ganggu pikiranmu."],"happy");
  else respond(...[
    [["Boleh banget.","Aku temenin di sini, ya."],"happy"],
    [["Hmm, aku penasaran.","Ceritain sedikit lagi, dong."],"thinking"],
    [["Iya, aku ngerti kok.","Pelan-pelan aja, Anzu."],"neutral"]
  ][state.variant++%3]);
}
function respond(lines,mood) {
  state.busy=true;syncInputs();expression("thinking");
  typing(feed);bottom();
  $("#incoming").disabled=true;
  if(state.floating)peek("busy");
  const reply=dia([],time());
  function next(){
    const follow=nearEnd();
    $("#feed .typing")?.remove();
    reply.lines.push(lines[reply.lines.length]);
    if(reply.lines.length===1){
      active().messages.push(reply);
      const node=message(reply);node.classList.add("arrive");feed.append(node);
      expression(mood,3600);
    } else {
      const node=message(reply);
      node.querySelectorAll(".bubble")[reply.lines.length-1].classList.add("arrive");
      feed.lastElementChild.replaceWith(node);
    }
    if(follow)bottom();else $("#latest").hidden=false;
    if(reply.lines.length<lines.length)replyTimer=setTimeout(next,550);
    else {
      state.busy=false;syncInputs();
      if(state.floating){
        state.answer=lines.join(" ");
        peek("answer");
      }
    }
  }
  replyTimer=setTimeout(next,1150);
}

// The sheets share one focus boundary and a single return target.
function closeSheet() {
  if(shade.hidden)return;
  shade.hidden=true;
  $("#window").inert=state.floating;
  $("#portrait").inert=false;
  returnTo?.focus({preventScroll:true});
}
function toggle(label,key,action){
  const row=el("div","option",label);
  const b=button("",()=>{action();b.setAttribute("aria-checked",state[key])},"");
  b.setAttribute("aria-label",label);b.setAttribute("role","switch");b.setAttribute("aria-checked",state[key]);
  row.append(b);return row;
}
function showSheet(name) {
  const titles={sidebar:"Conversations",search:"Search chats",settings:"Settings",profile:"Claudia",menu:"Options",attach:"Attachments"};
  if(shade.hidden)returnTo=document.activeElement;
  shade.hidden=false;shade.className=name;
  $("#window").inert=true;$("#portrait").inert=true;
  panel.replaceChildren();panel.setAttribute("aria-label",titles[name]);
  const row=(text,glyph,fn)=>button(text,fn,"row",glyph);
  if(name!=="menu"&&name!=="attach"){
    const head=el("div","line head");
    const close=button("",closeSheet,"","x");close.setAttribute("aria-label","Close");
    head.append(el("h2","",titles[name]),close);panel.append(head);
  }
  const newChat=()=> {
    state.sessions.unshift({title:"New chat",messages:[]});
    pickSession(0);
  };
  const contextToggle=()=>toggle("Desktop context","context",changeContext);
  switch(name){
    case "menu":
      panel.append(row("New chat","plus",newChat),row("Claudia’s profile","stars",()=>showSheet("profile")),
        row("Settings","tune",()=>showSheet("settings")),el("hr",""),row("Floating Peek","expand",()=>setView(true)));
      if (controls.hidden && !$("#show").offsetWidth) {
        panel.append(row("Preview controls","tune",()=>{closeSheet();hideControls(false)}));
      }
      break;
    case "attach":
      for(const [label,glyph,preview] of [
        ["Clipboard text","clipboard","Clipboard · Rapat desain besok jam 9"],
        ["Capture area","image","Area · 640 × 480 px"],
        ["Full screen","monitor","Screen · 1920 × 1080 px"]
      ])panel.append(row(label,glyph,()=>{
        state.attachment=preview;closeSheet();extras();bottom();draft.focus();
      }));
      panel.append(el("p","","Sample attachments only."));
      break;
    case "sidebar":
      panel.append(row("New chat","plus",newChat),row("Search chats","search",()=>showSheet("search")),
        el("div","sectionTitle","Today"));
      state.sessions.forEach((s,i)=>{
        const b=row("","chat",()=>pickSession(i));
        b.append(el("span","",s.title));b.classList.toggle("active",i===state.index);panel.append(b);
      });
      panel.append(el("div","spacer"),contextToggle(),row("Settings","tune",()=>showSheet("settings")));
      break;
    case "profile":{
      const profile=el("div","staging");
      const desc=el("div","");
      desc.append(el("strong","","Dia Viekone"),el("p","","Desktop companion"));
      profile.append(art(state.emotion,""),desc);
      panel.append(profile,contextToggle(),el("p","",state.context?"Sample context · VSCodium · 21:08":"Desktop details are hidden."),
        row("Settings","tune",()=>showSheet("settings")));
      break;
    }
    case "settings":{
      const providers={Gemini:["Gemini 3 Flash","Gemini 2.5 Pro"],Ollama:["Qwen 2.5 · 3B","Gemma 3 · 4B"]};
      function field(label,values,key,change){
        const l=el("label","field",label),select=el("select","");
        values.forEach(v=>select.add(new Option(v,v))); select.value=state[key];
        select.onchange=()=>{state[key]=select.value;change?.()};
        l.append(select);panel.append(l);return select;
      }
      const provider=field("Provider",Object.keys(providers),"provider",()=>{
        state.model=providers[state.provider][0];showSheet("settings");$("#sheet select").focus();
      });
      provider.setAttribute("aria-label","Provider");
      field("Model",providers[state.provider],"model");
      panel.append(contextToggle(),toggle("Ambient tint","tint",toggleTint),toggle("Reduced motion","reduced",toggleMotion),
        el("p","","Simulated settings. No provider or device is connected."),button("Done",closeSheet,"primary"));
      break;
    }
    case "search":{
      const input=el("input","");input.id="query";input.placeholder="Search all conversations";
      input.setAttribute("aria-label","Search messages"); input.autocomplete="off";
      const list=el("div","");list.id="matches";
      input.oninput=()=>{
        list.replaceChildren();
        const term=input.value.toLowerCase().trim();
        state.sessions.forEach((s,i)=>s.messages.forEach((m,j)=>{
          const text=m.lines?.join(" ")||m.result;
          if(!text||!text.toLowerCase().includes(term))return;
          const b=button("",()=>{
            if(state.index!==i)pickSession(i);else closeSheet();
            const node=feed.children[j+1];node.scrollIntoView({block:"nearest"});node.classList.add("mark");
          },"row");
          b.append(el("small","",s.title),el("span","",text));list.append(b);
        }));
        if(!list.childElementCount)list.append(el("p","","No messages found."));
      };
      panel.append(input,list);input.oninput();break;
    }
  }
  (panel.querySelector("input,button.row")||panel).focus({preventScroll:true});
}
all("[data-open]").forEach(b=>b.onclick=()=>showSheet(b.dataset.open));
shade.onclick=e=>{if(e.target===shade)closeSheet()};
function changeContext(){
  state.context=!state.context;
  updateContext();
  if(!shade.hidden && shade.className==="profile")showSheet("profile");
}
function updateContext(){
  const label="Desktop context "+(state.context?"on":"off");
  $("#context").title=label;$("#context").setAttribute("aria-label",label);
  $("#context").setAttribute("aria-pressed",state.context);
}
$("#context").onclick=()=>{changeContext();announce($("#context").title)};
function pickSession(index){
  closeSheet();clearTimeout(replyTimer);
  state.index=index;state.busy=false;state.quote=state.attachment=null;
  draft.value=ask.value="";
  state.scene=active().messages.slice().reverse().find(m=>m.kind)?.kind || (active().messages.length?"conversation":"empty");
  $("#scene").value=state.scene[0].toUpperCase()+state.scene.slice(1);
  render();extras();bottom();
  expression(state.scene==="conversation"?"neutral":state.scene==="empty"?"happy":"worried");
}
function scene(value) {
  setView(false);state.sessions=sessions();
  state.clock=1270;state.variant=0;
  if(value==="Empty")state.sessions.unshift({title:"New chat",messages:[]});
  if(value==="Permission")state.sessions[0].messages.push(user("Bisa ringkas teks di clipboard-ku?","21:09"),{kind:"permission"});
  if(value==="Error")state.sessions[0].messages.push(user("Pasang timer 25 menit, ya.","21:09"),
    {result:"Focus timer started · 25 min",glyph:"clock"},{kind:"error"});
  pickSession(0);
}

// The desktop anchor doesn't resize or reflow when the conversation folds away.
function setView(floating) {
  closeSheet();
  state.floating=floating;
  root.classList.toggle("floating",floating);
  document.body.classList.toggle("in-peek",floating);
  $("#window").inert=floating;
  const label=floating?"Quick Ask · Click to toggle":"Claudia’s profile";
  $("#portrait").setAttribute("aria-label",label);
  $("#incoming").hidden=!floating;$("#incoming").disabled=state.busy;
  segment("view",floating?"peek":"main");peek("idle");syncInputs();
  if(floating && !controls.contains(document.activeElement))$("#portrait").focus({preventScroll:true});
}
function scheduleHide(){
  clearTimeout(peekTimer);
  if(["answer","incoming","done"].includes(state.peek))
    peekTimer=setTimeout(()=>{
      if($("#peek").matches(":hover,:focus-within")||$("#portrait").matches(":hover"))scheduleHide();
      else peek("idle");
    },12000);
}
function peek(mode){
  state.peek=mode;
  const box=$("#peek"), log=$("#peekLog"),actions=$("#peekActions");
  box.inert=mode==="idle";
  box.dataset.mode=mode;
  if(box.inert){ clearTimeout(peekTimer);return; }
  box.hidden=false;
  $("#quick").hidden=mode!=="ask";
  log.replaceChildren();actions.replaceChildren();
  $("#incoming").disabled=state.busy;
  $("#peekTitle").textContent=mode==="ask"?"Quick Ask":"Claudia";
  const note=(text,cls="")=>log.append(el("p",cls,text));
  if(mode==="busy"||mode==="answer"){
    if(state.question)note(state.question,"question");
    if(mode==="busy")typing(log);else note(state.answer);
    log.scrollTop=log.scrollHeight;
  }
  if(mode==="incoming"){
    note("Udah satu sesi, Anzu. Mau rehat lima menit dulu?");
    actions.append(button("Start break",()=>{
      append({result:"Break started · 5 min",glyph:"clock"});
      expression("happy",3000);peek("done");
    },"primary","clock"));
  }
  if(mode==="done")note("Oke, lima menit mulai sekarang. Minum dulu, ya~");
  if(mode==="review")note("Open chat to review this request.");
  if(["answer","incoming","done"].includes(mode))
    actions.append(button("Reply",()=>peek("ask"),mode==="incoming"?"secondary":"primary","reply"));
  if(mode==="ask")ask.focus();
  scheduleHide();
}
$("#portrait").onclick=()=>{
  if(!state.floating)showSheet("profile");
  else peek(state.peek==="idle"?(state.busy?"busy":"ask"):"idle");
};
$("#minimize").onclick=()=>setView(true);
$("#restore").onclick=()=>{setView(false);bottom();draft.focus()};
$("#collapse").onclick=()=>{peek("idle");$("#portrait").focus()};
$("#incoming").onclick=()=>{
  if(state.busy)return;
  append(dia(["Udah satu sesi, Anzu. Mau rehat lima menit dulu?"],time()));
  expression("happy",3200);peek("incoming");
};

// Prototype controls
function segment(id,value) {
  all("#"+id+" button").forEach(b=>b.setAttribute("aria-pressed",b.value===String(value)));
}
function changeSize(width){
  const follow=nearEnd();
  root.classList.toggle("compact",width==="360");
  segment("size",width);move(0,0);resizeDraft();
  if(follow)bottom();
}
function scaleAvatar(size){
  root.style.setProperty("--avatar",size+"px");segment("scale",size);
}
function wallpaper(value){
  state.desktop=value;segment("desktop",value);landscape(value==="bright");
}
function visuals(){
  $("#tint").setAttribute("aria-checked",state.tint);
  $("#reduce").setAttribute("aria-checked",state.reduced);
  document.body.classList.toggle("reduced",state.reduced);
}
function toggleTint(){
  state.tint=!state.tint;
  root.style.setProperty("--tone",state.tint?colors[state.emotion]:"145,151,158");
  visuals();
}
function toggleMotion(){state.reduced=!state.reduced;visuals()}
$("#tint").onclick=toggleTint;$("#reduce").onclick=toggleMotion;
$("#scene").onchange=e=>scene(e.target.value);
$("#emotion").onchange=e=>expression(e.target.value.toLowerCase());
for(const [id,change] of Object.entries({size:changeSize,view:v=>setView(v==="peek"),desktop:wallpaper,scale:scaleAvatar})){
  all("#"+id+" button").forEach(b=>b.onclick=()=>change(b.value));
}
function hideControls(hidden){
  controls.hidden=hidden;$("#show").hidden=!hidden;
}
$("#show").onclick=()=>hideControls(false);$("#hide").onclick=()=>hideControls(true);
document.addEventListener("keydown",e=>{
  if(e.key==="Escape"){
    if(!shade.hidden)closeSheet();
    else if(state.floating)peek("idle");
    else if(state.quote||state.attachment){state.quote=state.attachment=null;extras()}
    else hideControls(true);
  }
  if(e.key==="Tab"&&!shade.hidden){
    const nodes=all("#sheet button,#sheet input,#sheet select");
    if(e.shiftKey&&(document.activeElement===nodes[0]||document.activeElement===panel)){
      e.preventDefault();nodes.at(-1).focus();
    } else if(!e.shiftKey&&document.activeElement===nodes.at(-1)){
      e.preventDefault();nodes[0].focus();
    }
  }
  if(e.key.toLowerCase()==="f"&&(e.ctrlKey||e.metaKey)){
    e.preventDefault();setView(false);showSheet("search");
  }
  if(e.key.toLowerCase()==="p"&&!e.ctrlKey&&!e.metaKey&&!e.altKey&&!e.target.matches("input,textarea,select"))
    hideControls(!controls.hidden);
});
let drag,dx=0,dy=0,resizeTimer;
function move(x,y){
  const maxX=Math.max(0,(innerWidth-root.offsetWidth)/2);
  const maxY=Math.max(0,(innerHeight-52-root.offsetHeight)/2);
  dx=Math.max(-maxX,Math.min(maxX,x));dy=Math.max(-maxY,Math.min(maxY,y));
  root.style.setProperty("--dx",dx+"px");root.style.setProperty("--dy",dy+"px");
}
$("#drag").onpointerdown=e=>{
  if(e.button!==0)return;
  e.currentTarget.setPointerCapture(e.pointerId);drag=[e.clientX-dx,e.clientY-dy];
};
$("#drag").onpointermove=e=>{if(drag)move(e.clientX-drag[0],e.clientY-drag[1])};
$("#drag").onlostpointercapture=()=>drag=null;
window.addEventListener("resize",()=>{
  clearTimeout(resizeTimer);
  resizeTimer=setTimeout(()=>{landscape(state.desktop==="bright");move(dx,dy);resizeDraft()},130);
});
function reset(){
  clearTimeout(replyTimer);clearTimeout(peekTimer);$("#toast").hidden=true;
  state={sessions:sessions(),index:0,context:true,tint:true,reduced:motionQuery.matches,
    provider:"Gemini",model:"Gemini 3 Flash",clock:1270,variant:0};
  visuals();updateContext();changeSize("420");scaleAvatar(64);wallpaper("dark");
  scene("Conversation");
  requestAnimationFrame(bottom);
}
$("#reset").onclick=reset;
function fitViewport() {
  if (innerWidth < 1000) hideControls(true);
  if (innerHeight < 640 || innerWidth < 420) changeSize("360");
}
reset();
fitViewport();
