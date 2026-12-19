// HID-Bruecke fuer Ultar-Pruefung: UART0 (CH343, an .68) nimmt Befehle, natives USB (an server3) ist Tastatur+Maus.
// Befehle (eine Zeile): T <text> | K <taste>[+<taste>] | M <dx> <dy> | C [l|r] | D (doppelklick) | W <rad> | P (ping)
#include "USB.h"
#include "USBHIDKeyboard.h"
#include "USBHIDMouse.h"
USBHIDKeyboard Kb; USBHIDMouse Ms;
uint8_t key(const String&n){
  if(n=="enter")return KEY_RETURN; if(n=="esc")return KEY_ESC; if(n=="tab")return KEY_TAB; if(n=="bs")return KEY_BACKSPACE;
  if(n=="ctrl")return KEY_LEFT_CTRL; if(n=="alt")return KEY_LEFT_ALT; if(n=="shift")return KEY_LEFT_SHIFT; if(n=="super")return KEY_LEFT_GUI;
  if(n=="up")return KEY_UP_ARROW; if(n=="down")return KEY_DOWN_ARROW; if(n=="left")return KEY_LEFT_ARROW; if(n=="right")return KEY_RIGHT_ARROW;
  if(n=="del")return KEY_DELETE; if(n=="space")return ' ';
  if(n.length()>1&&n[0]=='f'){int f=n.substring(1).toInt(); if(f>=1&&f<=12)return KEY_F1+f-1;}
  return n.length()?n[0]:0;}
void setup(){Serial0.begin(115200); Kb.begin(); Ms.begin(); USB.productName("Ultar-Pruef-HID"); USB.begin(); Serial0.println("BEREIT");}
void loop(){
  if(!Serial0.available())return; String l=Serial0.readStringUntil('\n'); l.trim(); if(!l.length())return;
  char c=l[0]; String a=l.length()>2?l.substring(2):"";
  if(c=='T'){Kb.print(a);}
  else if(c=='K'){int s=0; while(true){int p=a.indexOf('+',s); String k=p<0?a.substring(s):a.substring(s,p); Kb.press(key(k)); if(p<0)break; s=p+1;} delay(60); Kb.releaseAll();}
  else if(c=='M'){int sp=a.indexOf(' '); long x=a.substring(0,sp).toInt(), y=a.substring(sp+1).toInt(); while(x||y){int dx=constrain(x,-127,127), dy=constrain(y,-127,127); Ms.move(dx,dy); x-=dx; y-=dy; delay(5);}}
  else if(c=='C'){Ms.click(a=="r"?MOUSE_RIGHT:MOUSE_LEFT);}
  else if(c=='D'){Ms.click(MOUSE_LEFT); delay(80); Ms.click(MOUSE_LEFT);}
  else if(c=='W'){Ms.move(0,0,a.toInt());}
  Serial0.println("OK "+l);
}
