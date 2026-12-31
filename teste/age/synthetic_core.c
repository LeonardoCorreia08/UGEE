/* Original synthetic Libretro test core. No external content or commercial game. */
#include <stdbool.h>
#include <stdint.h>
#include "../../emuladores/atari2600/live-proxy/libretro_min.h"
static retro_environment_t env;
static retro_video_refresh_t video;
static retro_input_poll_t poll;
static retro_input_state_t input;
static retro_audio_sample_batch_t batch;
static uint32_t frame[224][320];
static int16_t silent[800*2];
static unsigned tick;
unsigned retro_api_version(void){ return RETRO_API_VERSION; }
void retro_set_environment(retro_environment_t cb){env=cb;}
void retro_set_video_refresh(retro_video_refresh_t cb){video=cb;}
void retro_set_audio_sample(retro_audio_sample_t cb){(void)cb;}
void retro_set_audio_sample_batch(retro_audio_sample_batch_t cb){batch=cb;}
void retro_set_input_poll(retro_input_poll_t cb){poll=cb;}
void retro_set_input_state(retro_input_state_t cb){input=cb;}
void retro_init(void){tick=0;}
void retro_deinit(void){}
void retro_get_system_info(struct retro_system_info* info){
    *info=(struct retro_system_info){"UGEE Synthetic Test","1","bin",false,false};
}
void retro_get_system_av_info(struct retro_system_av_info* info){
    *info=(struct retro_system_av_info){{320,224,320,224,4.0f/3.0f},{60.0,48000.0}};
}
void retro_set_controller_port_device(unsigned p,unsigned d){(void)p;(void)d;}
bool retro_load_game(const struct retro_game_info* game){
    (void)game; unsigned format=RETRO_PIXEL_FORMAT_XRGB8888;return env(RETRO_ENVIRONMENT_SET_PIXEL_FORMAT,&format);
}
bool retro_load_game_special(unsigned type,const struct retro_game_info* info,size_t n){(void)type;(void)info;(void)n;return false;}
void retro_unload_game(void){}
void retro_reset(void){tick=0;}
unsigned retro_get_region(void){return 0;}
size_t retro_serialize_size(void){return 0;}
bool retro_serialize(void*d,size_t n){(void)d;(void)n;return false;}
bool retro_unserialize(const void*d,size_t n){(void)d;(void)n;return false;}
void retro_cheat_reset(void){}
void retro_cheat_set(unsigned i,bool e,const char*c){(void)i;(void)e;(void)c;}
void* retro_get_memory_data(unsigned i){(void)i;return 0;}
size_t retro_get_memory_size(unsigned i){(void)i;return 0;}
void retro_run(void){
    if(poll)poll();
    if(input)(void)input(0,RETRO_DEVICE_JOYPAD,0,RETRO_DEVICE_ID_JOYPAD_B);
    for(unsigned y=0;y<224;y++)for(unsigned x=0;x<320;x++){
        uint32_t v=0x121c26;
        if(y>=30 && y<180 && x>=30 && x<y+20)v=0xe4a440;
        if(x==245&&y>=20&&y<=220)v=0xf5f5f5;
        if(y==10&&x==270)v=0xf23c55;
        if(y>60&&y<160&&x>=280&&x<320)v=(100+x-280)<<16|(130+x-280)<<8|(160+x-280);
        if(y>=190&&y<210&&x>=10+tick%40&&x<30+tick%40)v=0x41b4e8;
        frame[y][x]=v;
    }
    video(frame,320,224,sizeof(frame[0]));
    if(batch)batch(silent,800);
    tick++;
}
