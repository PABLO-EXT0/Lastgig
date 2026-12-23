/* The drawings of the house, ported from the approved mockup. All input is numbers and flags. */
export const NET = "#e23a26";
export const HOME = "#0b8a78";

export type Point = [number, number];

const r = (x: number, y: number, w: number, h: number, f: string, rx = 0) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="${f}" rx="${rx}"/>`;
const p = (d: string, f: string, x = "") => `<path d="${d}" fill="${f}" ${x}/>`;
const g = (x: number, y: number, s: number, inner: string) => `<g transform="translate(${x} ${y}) scale(${s})">${inner}</g>`;

/* props stand on y=0, centred on x=0 */
const laptop = (on: boolean) =>
  r(-92,-58,184,9,"#8a4b2a",3)+r(-82,-49,9,49,"#6b3820")+r(73,-49,9,49,"#6b3820")+r(-46,-132,92,64,"#22323c",6)+r(-41,-127,82,54,on?"#7fd6ff":"#33444e",3)+(on?p("M-41-127h50l-34 54h-16z","#b9e9ff"):"")+p("M-56-68H56l8 10H-64z","#c8d0d4")+r(-64,-60,128,3,"#93a0a6")
  +p("M66-58h20v-4H78v-34l-16-20-3 3 14 19v32h-7z","#3b4b54")+p("M48-124l20-14 12 15-22 12z","#e23a26")+p("M54-112 36-58h44L64-114z","#fff2b0",'opacity=".55"')+r(-78,-74,10,16,"#e9a13b",2);
const phone = (on: boolean) => r(-34,-46,68,46,"#8a4b2a",4)+r(-28,-38,56,14,"#a9623a",2)+r(-5,-33,10,4,"#5b2f1a",2)+`<g transform="rotate(7 0 -84)">`+r(-19,-124,38,76,"#22323c",7)+r(-15,-118,30,64,on?"#ffd166":"#33444e",3)+(on?p("M-15-118h20l-20 40z","#ffe9ae"):"")+`</g>`;
const bed = r(-90,-40,180,30,"#2e7f8c",10)+r(-90,-18,180,10,"#8a4b2a")+r(-90,-88,12,88,"#8a4b2a",4)+r(80,-34,10,34,"#8a4b2a",3)+r(-74,-58,52,24,"#fff",10)+p("M-30-46h104a12 12 0 0 1 12 12v18H-30z","#1f5f6d")+p("M-30-46h26v30h-26z","#3fa0ae");
const tv = r(-84,-34,168,34,"#6b3820",4)+r(-76,-27,72,20,"#8a4b2a",2)+r(4,-27,72,20,"#8a4b2a",2)+r(-6,-44,12,10,"#22323c")+r(-66,-126,132,82,"#22323c",5)+r(-61,-121,122,72,"#e98b6a",2)+p("M-61-65l34-30 24 18 26-26 38 32v22h-122z","#b24a52")+`<circle cx="30" cy="-100" r="10" fill="#ffe3a3"/>`;
const plant = r(-13,-24,26,24,"#c65a34",3)+p("M0-24c-30-8-28-46-24-56 14 8 24 30 24 56zM0-24c30-8 28-40 26-52-16 8-26 26-26 52zM0-24c-8-26-2-52 4-66 8 18 6 46-4 66z","#2d7d54")+p("M0-24c-8-26-2-52 4-66 2 18 2 46-4 66z","#4da273");
const router = r(-44,-3,88,8,"#8a4b2a",2)+r(-30,-18,60,15,"#22323c",4)+r(-24,-50,5,34,"#22323c",2)+r(19,-50,5,34,"#22323c",2)+`<circle cx="-14" cy="-10" r="2.6" fill="#8ef0c0"/><circle cx="-4" cy="-10" r="2.6" fill="#8ef0c0"/>`;
const defs = `<defs><linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#17465c"/><stop offset=".6" stop-color="#c9786a"/><stop offset="1" stop-color="#ffb27d"/></linearGradient><linearGradient id="wm" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffe2a8"/><stop offset="1" stop-color="#fff3dc"/></linearGradient></defs>`;
const hills = (w: number, h: number) => `<circle cx="${w*.86}" cy="${h*.62}" r="${Math.min(70,w*.12)}" fill="#ffd9a0"/>`+p(`M0 ${h*.74}Q${w*.2} ${h*.6} ${w*.45} ${h*.73}T${w} ${h*.66}V${h}H0z`,"#8d5a62")+p(`M0 ${h*.86}Q${w*.3} ${h*.74} ${w*.6} ${h*.84}T${w} ${h*.79}V${h}H0z`,"#3f4a56");
const cable = (pts: Point[]) => `<polyline points="${pts.map((q) => q.join()).join(" ")}" fill="none" stroke="#1d2a33" stroke-width="3" stroke-linejoin="round" opacity=".8"/>`;
const wallShell = (x: number, y: number, w: number, h: number, mid = 0, split = 0) => r(x-12,y-6,w+24,h+6,"#7a3b2c",3)+r(x,y,w,h,"url(#wm)")+(mid ? r(x,mid-7,w,14,"#7a3b2c")+r(x+split-6,y,12,h,"#7a3b2c") : "");

/* The house is always drawn after dark: every drawing below goes through `night`. */
const NIGHT: Record<string, string> = {
  "#17465c": "#081a25", "#c9786a": "#3b2a3a", "#ffb27d": "#70433a",
  "#ffe2a8": "#4a3a2a", "#fff3dc": "#2b2a2c",
  "#ffd9a0": "#8f7060", "#8d5a62": "#33252f", "#3f4a56": "#1b2832", "#1d2a33": "#071218",
  "#7a3b2c": "#63342a", "#fff": "#7c929b", "#b9c4c9": "#3d5661", "#e9edef": "#1f333d",
  "#c99a5e": "#6d5537", "#c8d0d4": "#6f828b", "#e98b6a": "#8a4d42",
};
const night = (svg: string) =>
  svg
    // Cables are dark on the warm walls, so they have to turn light.
    .replaceAll('stroke="#1d2a33"', 'stroke="#90a8b2"')
    .replace(/(fill|stop-color)="(#[0-9a-f]+)"/g, (all, attr, colour) => (colour in NIGHT ? `${attr}="${NIGHT[colour]}"` : all));

/* moving dots along a polyline */
function along(pts: Point[], k: number): [number, number, number] {
  let total = 0;
  const seg: number[] = [];
  for (let i = 1; i < pts.length; i++) {
    const l = Math.hypot(pts[i][0]-pts[i-1][0], pts[i][1]-pts[i-1][1]);
    seg.push(l);
    total += l;
  }
  let d = k*total;
  for (let i = 0; i < seg.length; i++) {
    if (d <= seg[i]) {
      const f = seg[i] ? d/seg[i] : 0;
      return [pts[i][0]+(pts[i+1][0]-pts[i][0])*f, pts[i][1]+(pts[i+1][1]-pts[i][1])*f, total];
    }
    d -= seg[i];
  }
  return [...pts[pts.length-1], total];
}

export interface Flow { pts: Point[]; r: number; c: string }

export const dots = (flows: Flow[], t: number) => flows.map((f) => {
  if (!(f.r > 0)) return "";
  const length = along(f.pts, 1)[2], gap = Math.max(22, 96-Math.sqrt(f.r)*24), n = Math.max(1, Math.round(length/gap)), size = Math.min(9, 4.5+Math.sqrt(f.r));
  return Array.from({ length: n }, (_, i) => {
    const [x, y] = along(f.pts, ((i/n + (t*90)/length) % 1 + 1) % 1);
    return `<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${size.toFixed(1)}" fill="${f.c}" stroke="#fff" stroke-width="2"/>`;
  }).join("");
}).join("");

export interface HomeLayout {
  svg: string;
  pc: Point[];
  phone: Point[];
  tv: Point[];
  toMeter: Point[];
  labels: { phone: Point; pc: Point; other: Point };
}

export function homeLayout(o: { w: number; h: number; wide: boolean; meterTop: number; meterHeight: number; pcOn: boolean; phoneOn: boolean }): HomeLayout {
  const { w, h, wide: pc } = o;
  const x = pc ? Math.max(28, w*.035) : 22, hw = pc ? w-x-300 : w-44, y = pc ? 118 : 232, bot = h-(pc ? 44 : 30), mid = Math.round(y+(bot-y)*.5), split = hw*.5, k = Math.max(.3, Math.min(1.25, (hw/2)/(pc ? 262 : 206), (mid-y)/(pc ? 176 : 190)));
  const L = x+split/2, R = x+split+split/2, peak = pc ? 18 : 160, rt: Point = [x+split+split*.5, y+(mid-y)*(pc ? .56 : .5)];
  const wallx = x+hw+6, mBottom = o.meterTop+o.meterHeight;
  const out: Point[] = pc ? [[rt[0]+30*k, rt[1]-8], [wallx+14, rt[1]-8]] : [[rt[0], rt[1]-46*k], [rt[0], mBottom-2]];
  const toMeter: Point[] = pc ? [...out, [w-262, rt[1]-8]] : out;
  const pcPts: Point[] = [[rt[0]-30*k, rt[1]-8], [x+split-14, rt[1]-8], [x+split-14, bot-30], [L+70*k, bot-30], [L+40*k, bot-66*k*(pc?1:.86)]];
  const bedx = L+(pc ? 68*k : 42*k);
  const phPts: Point[] = [[rt[0]-30*k, rt[1]-22], [bedx+14*k, rt[1]-22], [bedx, mid-7-84*k]];
  const tvPts: Point[] = [[rt[0], rt[1]+6], [rt[0], bot-126*k*(pc?1:.86)]];
  const oldWin = (cx: number, cy: number, s: number) => r(cx-26*s,cy-32*s,52*s,64*s,"#fff",3)+r(cx-21*s,cy-27*s,42*s,54*s,"#2f647a")+r(cx-1.5*s,cy-27*s,3*s,54*s,"#fff")+r(cx-21*s,cy-2*s,42*s,3*s,"#fff");
  const svg = defs+`<rect width="${w}" height="${h}" fill="url(#sky)"/>`+hills(w,h)+r(0,bot,w,h-bot,"#1d2a33")+(pc ? r(w-146,mBottom-10,14,Math.max(0,bot-mBottom+12),"#22323c") : "")
    +p(`M${x-34} ${y}L${x+hw/2} ${peak}L${x+hw+34} ${y}z`,"#5b2230")+p(`M${x+hw/2} ${peak}L${x+hw+34} ${y}H${x+hw/2}z`,"#431722")+r(x+hw*.18,peak+(pc?6:4),pc?34:22,Math.max(0,y-peak-20),"#7a3b2c")+wallShell(x,y,hw,Math.max(0,bot-y),mid,split)
    +(o.phoneOn?"":r(x,y,split-6,mid-y-7,"#1d2a33").replace("/>",' opacity=".35"/>'))+(o.pcOn?"":r(x,mid+7,split-6,bot-mid-7,"#1d2a33").replace("/>",' opacity=".35"/>'))
    +(pc ? oldWin(x+split*.16,y+(mid-y)*.34,k)+oldWin(L-70*k,mid+(bot-mid)*.32,k*.9) : "")+(pc ? g(L-50*k,mid-7,k*.84,bed) : g(L-30*k,mid-7,k*.62,bed))+g(bedx,mid-7,k,phone(o.phoneOn))
    +cable(pcPts)+cable(tvPts)+cable(toMeter)+g(L-(pc?0:8),bot,k*(pc?1:.86),laptop(o.pcOn))+g(R,bot,k*(pc?1:.86),tv)+(pc ? g(x+hw-32*k,bot,k,plant) : "")+g(rt[0],rt[1],k,router)
    +(pc ? r(wallx-9,rt[1]-20,24,24,"#22323c",4) : "");
  return { svg: night(svg), pc: pcPts, phone: phPts, tv: tvPts, toMeter, labels: { phone: [L, y+10], pc: [L, mid+15], other: [R, mid+15] } };
}

export function checkLayout(w: number, h: number, pc: boolean) {
  const x = pc ? 50 : 18, hw = w*(pc?.68:.64), y = 92, bot = h-24, k = Math.max(.3, Math.min(1.35, hw/(pc?430:400), (bot-y)/185)), a = x+hw*.27, b = x+hw*.76, cy = y+34;
  const m: Point = [x+hw+(w-x-hw)/2+4, y+58];
  const local: Point[] = [[a,bot-132*k],[a,cy],[b,cy],[b,bot-124*k]];
  const leak: Point[] = [[b+14,bot-124*k],[b+14,cy+16],[m[0]-(pc?56:32),cy+16]];
  const svg = defs+`<rect width="${w}" height="${h}" fill="url(#sky)"/>`+hills(w,h)+r(0,bot,w,24,"#1d2a33")+p(`M${x-28} ${y}L${x+hw/2} 16L${x+hw+28} ${y}z`,"#5b2230")+p(`M${x+hw/2} 16L${x+hw+28} ${y}H${x+hw/2}z`,"#431722")+wallShell(x,y,hw,Math.max(0,bot-y))+cable(local)+cable(leak)+g(a,bot,k,laptop(true))+g(b,bot,k,phone(true))
    +r(m[0]-6,y+100,12,Math.max(0,bot-y-98),"#22323c")+r(m[0]-(pc?66:38),y,pc?132:76,pc?124:112,"#b9c4c9",14)+r(m[0]-(pc?60:33),y+6,pc?120:66,pc?112:100,"#e9edef",10);
  return { svg: night(svg), local, leak, tags: { local: [(a+b)/2, y+46] as Point, leak: [m[0], y+(pc?28:26)] as Point } };
}

/** A door, wider open the more the app has used. */
export function door(share: number, shut: boolean) {
  const o = shut ? 0 : .14+.76*Math.sqrt(share), x0 = 62, w = 76, dx = w*(1-o*.72);
  return night(r(-60,106,320,12,"#c99a5e")+(shut ? "" : p(`M${x0+dx} 106L${x0+w} 106L${x0+w+46*o} 118H${x0+dx-20*o}z`,"#ff9d7e"))+r(x0-7,8,w+14,98,"#7a3b2c",3)+r(x0,15,w,91,shut?"#5b2230":"#ffb27d")+(shut ? "" : p(`M${x0} 80q20-16 40-6t36-8v40H${x0}z`,"#c9786a"))+p(`M${x0} 15L${x0+dx} ${15+o*9}V${106+o*7}L${x0} 106z`, shut?"#9a8f7c":"#e23a26")+p(`M${x0+dx*.18} ${26+o*2}L${x0+dx*.8} ${26+o*7}V${56+o*4}L${x0+dx*.18} 56z`, shut?"#857b69":"#c42d1b")+`<circle cx="${x0+dx*.84}" cy="${66+o*4}" r="3.6" fill="#ffd9a0"/>`);
}
