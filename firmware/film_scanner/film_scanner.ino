#include <Stepper.h>
#include <Servo.h>

// Film scanner: three buttons + laptop control.
//
// Buttons: each one goes between its pin and GND, no resistor needed
// (the Arduino's internal pull-ups are used). D10, D11, D12 sit right next
// to a GND pin on the Uno header.
//   BACK / FWD   hold to lift the frame and move the film slowly backwards / forwards
//                for as long as you hold it. Keep holding and it speeds up after a second.
//   FRAME        next frame. With scan.py listening, the laptop takes the picture first,
//                then the film advances one frame. Without the laptop the film just advances.
//
// Laptop commands over USB (9600 baud), each answered with OK
//   M<steps>  lift, move that many steps (negative = backwards), lower
//   F<steps>  set how many steps the FRAME button advances (default: one 35mm frame)
//   +  /  -   nudge the film a little

const int PIN_BACK = 10;
const int PIN_FWD = 11;
const int PIN_FRAME = 12;

const int STEPS_PER_REV = 2048;    // 28BYJ-48 as seen by the Stepper library
const int NUDGE = 20;              // about 0.5 mm of film
const int PLATE_UP = 35, PLATE_DOWN = 0;  // servo angles, tune
const int JOG_SLOW = 2, JOG_FAST = 10;    // rpm when you start holding / after JOG_RAMP_MS
const unsigned long JOG_RAMP_MS = 1000;
const int RUN_SPEED = 10;          // rpm for full-frame moves, this motor tops out near 15

long frameSteps = 1630;            // one standard 35mm frame with the 10-tooth sprocket
bool frameWasDown;

Stepper film(STEPS_PER_REV, 4, 6, 5, 7);  // IN1, IN3, IN2, IN4
Servo plate;

bool down(int pin) { return digitalRead(pin) == LOW; }

void setup() {
  Serial.begin(9600);
  Serial.setTimeout(200);
  pinMode(PIN_BACK, INPUT_PULLUP);
  pinMode(PIN_FWD, INPUT_PULLUP);
  pinMode(PIN_FRAME, INPUT_PULLUP);
  frameWasDown = down(PIN_FRAME);  // a button already held at power-up doesn't count as a press
  film.setSpeed(RUN_SPEED);
  plate.attach(9);
  plate.write(PLATE_DOWN);
}

void motorOff() {                  // stop the coils heating up
  for (int p = 4; p <= 7; p++) digitalWrite(p, LOW);
}

void move(long steps) {
  plate.write(PLATE_UP);   delay(300);
  film.step(steps);
  motorOff();
  plate.write(PLATE_DOWN); delay(500);  // let vibrations settle
}

void jog(int pin, int dir) {       // move for as long as the button is held
  plate.write(PLATE_UP); delay(300);
  unsigned long start = millis();
  while (down(pin)) {
    film.setSpeed(millis() - start < JOG_RAMP_MS ? JOG_SLOW : JOG_FAST);
    film.step(8 * dir);
  }
  film.setSpeed(RUN_SPEED);
  motorOff();
  plate.write(PLATE_DOWN); delay(500);
}

void click() {
  Serial.println("CLICK");
  // If scan.py is listening it answers S within a moment: it will take the picture
  // and then send the move itself. Otherwise advance one frame right away.
  unsigned long t = millis();
  while (millis() - t < 400) {
    if (Serial.available() && Serial.read() == 'S') return;
  }
  move(frameSteps);
}

void loop() {
  if (Serial.available()) {
    char c = Serial.read();
    if (c == 'M') { move(Serial.parseInt()); Serial.println("OK"); }
    else if (c == 'F') { frameSteps = Serial.parseInt(); Serial.println("OK"); }
    else if (c == '+') { move(NUDGE); Serial.println("OK"); }
    else if (c == '-') { move(-NUDGE); Serial.println("OK"); }
  }

  // Jog buttons: only one at a time, ignore both held together.
  bool fwd = down(PIN_FWD), back = down(PIN_BACK);
  if (fwd != back) {
    delay(30);                     // debounce
    if (fwd && down(PIN_FWD)) jog(PIN_FWD, 1);
    else if (back && down(PIN_BACK)) jog(PIN_BACK, -1);
  }

  // Frame button acts on the press itself, once per press. Unlike waiting for the
  // release, a stuck button can't freeze the sketch: it just never fires again.
  bool frameDown = down(PIN_FRAME);
  if (frameDown && !frameWasDown) {
    delay(30);                     // debounce
    if (down(PIN_FRAME)) click();
  }
  frameWasDown = frameDown;
}
