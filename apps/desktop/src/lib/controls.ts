export interface ControlBinding { keys:string[];action:string;symbol:string;unavailable:boolean }
const symbol=(action:string)=>({cross:'✕',circle:'○',square:'□',triangle:'△'}[action.toLowerCase()]??(/^(A|B|X|Y)$/.test(action)?action:''));
export function controlBindings(summary:string):ControlBinding[]{
  return summary.split(' · ').filter(Boolean).flatMap(text=>{
    const row=(keys:string[],action:string,unavailable=false)=>({keys,action,symbol:symbol(action),unavailable});
    if(/^no\s+/i.test(text))return [row([],text.replace(/^no\s+/i,''),true)];
    const equal=text.split(/\s*=\s*/);
    if(equal.length===2){const keys=equal[0].split(/\s+/),actions=equal[1].split(/\s+/);if(keys.length===actions.length)return keys.map((key,i)=>row([key],actions[i]));}
    if(/^arrows\s+/i.test(text))return [row(['ArrowUp','ArrowLeft','ArrowDown','ArrowRight'],text.replace(/^arrows\s+/i,''))];
    if(/^WASD\s+/i.test(text))return [row(['W','A','S','D'],text.slice(5))];
    if(/^mouse\s+/i.test(text))return [row(['Mouse'],text.slice(6))];
    const special=/^(Left Shift|Right Shift|Backspace|Space|Enter|Esc)\s+(.+)$/i.exec(text);
    if(special)return [row([({'left shift':'ShiftLeft','right shift':'ShiftRight',backspace:'Backspace',space:'Space',enter:'Enter',esc:'Escape'} as Record<string,string>)[special[1].toLowerCase()]],special[2])];
    const match=/^((?:F\d{1,2}|[A-Z0-9])(?:[\s/](?:F\d{1,2}|[A-Z0-9]))*)\s+(.+)$/.exec(text);
    if(match){const keys=match[1].split(/[\s/]/);const actions=match[2].split('/');return actions.length===keys.length?keys.map((key,i)=>row([key],actions[i])):[row(keys,match[2])];}
    return [row([],text)];
  });
}
const rows=[
  ['Escape','F1','F2','F3','F4','F5','F6','F7','F8','F9','F10','F11','F12'],
  ['1','2','3','4','5','6','7','8','9','0','-','=','Backspace'],
  ['Tab','Q','W','E','R','T','Y','U','I','O','P','[',']'],
  ['Caps','A','S','D','F','G','H','J','K','L',';','Enter'],
  ['ShiftLeft','Z','X','C','V','B','N','M',',','.','/','ShiftRight'],
  ['Ctrl','Alt','Space','Alt','Ctrl','ArrowLeft','ArrowDown','ArrowUp','ArrowRight'],
];
const widths:Record<string,number>={Backspace:2,Tab:1.5,Caps:1.8,Enter:2.2,ShiftLeft:2.3,ShiftRight:1.7,Space:5.5};
export const keyLabel=(key:string)=>({Escape:'Esc',ShiftLeft:'Shift',ShiftRight:'Shift',ArrowLeft:'←',ArrowRight:'→',ArrowUp:'↑',ArrowDown:'↓'}[key]??key);
export const keyboardRows=rows.map((row,y)=>{let x=8;return row.map(key=>{const width=(widths[key]??1)*42;const model={key,x,y:8+y*43,width,label:keyLabel(key)};x+=width+5;return model;});});
