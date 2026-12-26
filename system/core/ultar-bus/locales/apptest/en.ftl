# The test mode for one's own applications (ultar-apptestd, OFFEN-PLAN 5.16): the question to an
# administrator, why a test cannot begin, how it ended, what was found and what helps, and the
# decisions of the gate. Arabic is the source.
apptest.ask = Test {arg0} – at most {arg1 ->
    [one] 1 request
   *[other] {arg1} requests
} a second, {arg2} in all, for {arg3 ->
    [one] 1 minute
   *[other] {arg3} minutes
}. Confirm only what is yours or what its owner asked you to test
apptest.refused.busy = A test is running already
apptest.refused.person = Nobody is signed in
apptest.refused.none = No application was named
apptest.refused.address = “{arg0}” is no address of an application, like https://shop.example or http://127.0.0.1:8080
apptest.refused.ports = “{arg0}” are no ports, like 22,8000-8009
apptest.refused.unknown = “{arg0}” leads nowhere
apptest.refused.never = “{arg0}” leads to an address that is never tested
apptest.refused.limits = That is more than one test may ask for
apptest.refused.unusable = The test mode cannot run on this device
apptest.end.done = The test is complete
apptest.end.stopped = The test was stopped
apptest.end.declined = The test was not confirmed
apptest.end.over = The confirmed time was over
apptest.end.used_up = The confirmed number of requests was used up
apptest.end.failed = The test broke off
apptest.found.port = Port {arg0} is open: {arg1}
apptest.found.service = Port {arg0} is open to the network: {arg1}
apptest.found.silent = No answer on port {arg0}
apptest.found.version = It tells which software it runs: {arg0}
apptest.found.plain = The connection is not encrypted
apptest.found.password_plain = A password is asked for on a page that is not encrypted
apptest.found.tls = No encrypted connection came about
apptest.found.cert_time = The certificate is not valid today
apptest.found.cert_soon = The certificate ends within two weeks
apptest.found.cert_name = The certificate is for another name
apptest.found.cert_issuer = No known authority issued the certificate
apptest.found.headers = Protections are missing: {arg0}
apptest.found.cookie = The cookie {arg0} lacks {arg1}
apptest.found.trace = It sends back requests as it got them (TRACE)
apptest.found.exposed = Everyone can read {arg0}
apptest.found.listing = It lists the files of a folder
apptest.found.details = An error page shows the inside of the program
apptest.found.cors = Every other site may read answers meant for signed-in people
apptest.found.unproven = It is on the internet and does not show your code yet
apptest.found.leads_out = It leads to {arg0}, which was not confirmed
apptest.advice.port = Close it when nobody needs it from outside
apptest.advice.service = Let it answer only on its own computer (127.0.0.1), or put a firewall before it
apptest.advice.silent = Check whether the application runs and the port is right
apptest.advice.version = Switch the version off in the server's settings: it shows which known holes to try
apptest.advice.plain = Offer https and lead every http address there
apptest.advice.tls = Offer TLS 1.2 or 1.3 on this port
apptest.advice.cert = Have the certificate issued again – for this name, by a known authority, in good time
apptest.advice.headers = Send these headers with every page
apptest.advice.cookie = Set Secure, HttpOnly and SameSite when the cookie is set
apptest.advice.trace = Switch the method TRACE off in the server's settings
apptest.advice.exposed = Take the file out of the web folder and change every password and key in it
apptest.advice.listing = Switch the listing of folders off in the server's settings
apptest.advice.details = Show visitors a plain error page and write the details to a log
apptest.advice.cors = Name the sites that may read answers instead of repeating whoever asks
apptest.advice.unproven = Put the file {arg0} with the content {arg1} there and start the test again
apptest.advice.leads_out = Name it as an application of its own if it is yours
apptest.service.web = web server
apptest.service.unknown = unknown service
apptest.went.allowed = allowed, to {arg0}
apptest.went.moved = redirect allowed
apptest.went.stopped = stopped
apptest.went.over = refused: the time was over
apptest.went.used_up = refused: no requests left
apptest.went.unreadable = refused: no readable address
apptest.went.host = refused: this name was not confirmed
apptest.went.port = refused: this port was not confirmed
apptest.went.address = refused: the name leads to an address that was not confirmed
apptest.went.redirects = refused: too many redirects
apptest.went.refused = refused
