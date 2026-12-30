import json, os, socket, sys
s = socket.socket(socket.AF_UNIX)
s.bind(os.environ["RIG_VERIFY_SOCKET"])
s.listen()
c,_ = s.accept()
q=json.loads(c.recv(4096))
q[sys.argv[1]]+=1
c.sendall(json.dumps(q).encode()+b"\n")
