/* First job on the Mali-400 through Mesa lima and ultar-hal-mali: GBM device on the emulated
 * render node, EGL surfaceless context, FBO, clear + one triangle, glReadPixels. No headers
 * needed: everything through dlopen. Run with LD_PRELOAD=libultar_hal_mali.so. */
#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include <fcntl.h>
#include <dlfcn.h>
#include <time.h>
#include <stdlib.h>
typedef void *P; typedef int I; typedef unsigned U;
#define EGL_PLATFORM_GBM_KHR 0x31D7
#define EGL_NONE 0x3038
#define EGL_OPENGL_ES_API 0x30A0
#define EGL_CONTEXT_CLIENT_VERSION 0x3098
#define EGL_VENDOR 0x3053
#define EGL_EXTENSIONS 0x3055
#define GL_COLOR_BUFFER_BIT 0x4000
#define GL_TRIANGLES 4
#define GL_RGBA 0x1908
#define GL_UNSIGNED_BYTE 0x1401
#define GL_FRAMEBUFFER 0x8D40
#define GL_RENDERBUFFER 0x8D41
#define GL_RGBA4 0x8056
#define GL_RGB565 0x8D62
#define GL_COLOR_ATTACHMENT0 0x8CE0
#define GL_FRAMEBUFFER_COMPLETE 0x8CD5
#define GL_VERTEX_SHADER 0x8B31
#define GL_FRAGMENT_SHADER 0x8B30
#define GL_FLOAT 0x1406
#define GL_RENDERER 0x1F01
#define GL_VERSION 0x1F02
#define GL_TEXTURE_2D 0x0DE1
#define GL_COMPILE_STATUS 0x8B81
#define GL_LINK_STATUS 0x8B82
static P L(P h,const char*n){P f=dlsym(h,n); if(!f){fprintf(stderr,"missing %s\n",n);} return f;}
static double now(void){struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return t.tv_sec+t.tv_nsec/1e9;}
int main(int argc,char**argv){
  const char*node=getenv("ULTAR_MALI_NODE"); if(!node)node="/dev/dri/renderD128";
  P g=dlopen("libgbm.so.1",RTLD_NOW); P e=dlopen("libEGL.so.1",RTLD_NOW); P gl=dlopen("libGLESv2.so.2",RTLD_NOW);
  if(!g||!e||!gl){fprintf(stderr,"dlopen: %s\n",dlerror());return 2;}
  int fd=open(node,O_RDWR|O_CLOEXEC); printf("open %s -> %d\n",node,fd); if(fd<0)return 3;
  P (*gbm_create_device)(int)=L(g,"gbm_create_device");
  P dev=gbm_create_device(fd); printf("gbm device %p\n",dev); if(!dev)return 4;
  P (*getPD)(U,P,const intptr_t*)=L(e,"eglGetPlatformDisplay");
  I (*init)(P,I*,I*)=L(e,"eglInitialize"); const char*(*qs)(P,I)=L(e,"eglQueryString");
  I (*bind)(U)=L(e,"eglBindAPI"); P (*cc)(P,P,P,const I*)=L(e,"eglCreateContext");
  I (*mc)(P,P,P,P)=L(e,"eglMakeCurrent"); I (*geterr)(void)=L(e,"eglGetError");
  P dpy=getPD(EGL_PLATFORM_GBM_KHR,dev,NULL); I ma=0,mi=0;
  if(!dpy||!init(dpy,&ma,&mi)){printf("eglInitialize failed 0x%x\n",geterr());return 5;}
  printf("EGL %d.%d %s\n",ma,mi,qs(dpy,EGL_VENDOR));
  bind(EGL_OPENGL_ES_API); I ca[]={EGL_CONTEXT_CLIENT_VERSION,2,EGL_NONE};
  P ctx=cc(dpy,NULL,NULL,ca); if(!ctx){printf("context failed 0x%x\n",geterr());return 6;}
  if(!mc(dpy,NULL,NULL,ctx)){printf("make current failed 0x%x\n",geterr());return 7;}
  const char*(*gs)(U)=L(gl,"glGetString"); printf("GL_RENDERER %s | %s\n",gs(GL_RENDERER),gs(GL_VERSION));
  void(*genfb)(I,U*)=L(gl,"glGenFramebuffers"),(*bindfb)(U,U)=L(gl,"glBindFramebuffer"),(*gentex)(I,U*)=L(gl,"glGenTextures"),
      (*bindtex)(U,U)=L(gl,"glBindTexture"),(*teximg)(U,I,I,I,I,I,U,U,const P)=L(gl,"glTexImage2D"),
      (*fbtex)(U,U,U,U,I)=L(gl,"glFramebufferTexture2D"),(*clearc)(float,float,float,float)=L(gl,"glClearColor"),
      (*clear)(U)=L(gl,"glClear"),(*read)(I,I,I,I,U,U,P)=L(gl,"glReadPixels"),(*vp)(I,I,I,I)=L(gl,"glViewport"),
      (*finish)(void)=L(gl,"glFinish");
  U (*chk)(U)=L(gl,"glCheckFramebufferStatus");
  U (*cs)(U)=L(gl,"glCreateShader"); void(*ss)(U,I,const char**,const I*)=L(gl,"glShaderSource"),(*cps)(U)=L(gl,"glCompileShader");
  U (*cp)(void)=L(gl,"glCreateProgram"); void(*as)(U,U)=L(gl,"glAttachShader"),(*lp)(U)=L(gl,"glLinkProgram"),(*up)(U)=L(gl,"glUseProgram"),
      (*bal)(U,U,const char*)=L(gl,"glBindAttribLocation"),(*vap)(U,I,U,U,I,const P)=L(gl,"glVertexAttribPointer"),
      (*eva)(U)=L(gl,"glEnableVertexAttribArray"),(*da)(U,I,I)=L(gl,"glDrawArrays"),(*gsi)(U,U,I*)=L(gl,"glGetShaderiv"),(*gpi)(U,U,I*)=L(gl,"glGetProgramiv");
  int W=argc>2?atoi(argv[2]):64,H=argc>3?atoi(argv[3]):64; U fb,tex; gentex(1,&tex); bindtex(GL_TEXTURE_2D,tex); teximg(GL_TEXTURE_2D,0,GL_RGBA,W,H,0,GL_RGBA,GL_UNSIGNED_BYTE,NULL);
  genfb(1,&fb); bindfb(GL_FRAMEBUFFER,fb); fbtex(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,tex,0);
  printf("fbo status 0x%x\n",chk(GL_FRAMEBUFFER)); vp(0,0,W,H);
  const char*vs="attribute vec2 p; void main(){gl_Position=vec4(p,0.0,1.0);}";
  const char*fs="precision mediump float; void main(){gl_FragColor=vec4(0.0,1.0,0.0,1.0);}";
  U v=cs(GL_VERTEX_SHADER),f=cs(GL_FRAGMENT_SHADER); ss(v,1,&vs,0); cps(v); ss(f,1,&fs,0); cps(f); I ok1,ok2,ok3; gsi(v,GL_COMPILE_STATUS,&ok1); gsi(f,GL_COMPILE_STATUS,&ok2);
  U pr=cp(); as(pr,v); as(pr,f); bal(pr,0,"p"); lp(pr); gpi(pr,GL_LINK_STATUS,&ok3); printf("shaders %d %d link %d\n",ok1,ok2,ok3); up(pr);
  float tri[]={-1,-1, 1,-1, -1,1}; vap(0,2,GL_FLOAT,0,0,tri); eva(0);
  double t0=now(); int frames=argc>1?atoi(argv[1]):1, draws=argc>4?atoi(argv[4]):1; /* draws: same triangle N times per frame (fills the tile heap) */
  for(int i=0;i<frames;i++){ clearc(1,0,0,1); clear(GL_COLOR_BUFFER_BIT); for(int d=0;d<draws;d++) da(GL_TRIANGLES,0,3); finish(); }
  double t1=now();
  uint8_t *px=malloc((size_t)W*H*4); memset(px,0x55,(size_t)W*H*4); read(0,0,W,H,GL_RGBA,GL_UNSIGNED_BYTE,px);
  uint8_t*a=px+(2*W+2)*4,*b=px+((H-3)*W+W-3)*4;
  printf("pixel lower-left (in triangle) %d,%d,%d,%d  upper-right (clear) %d,%d,%d,%d  %d frame(s) %.2f ms each\n",a[0],a[1],a[2],a[3],b[0],b[1],b[2],b[3],frames,(t1-t0)*1000/frames);
  int good = a[0]==0&&a[1]==255&&a[2]==0 && b[0]==255&&b[1]==0&&b[2]==0;
  printf(good?"RESULT ok: the Mali-400 drew it\n":"RESULT wrong pixels\n");
  return good?0:1; }
