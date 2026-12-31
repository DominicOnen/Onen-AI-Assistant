import re

with open('onen_proto/onen_pb2_grpc.py', 'r') as f:
    content = f.read()
content = content.replace('import onen_pb2 as onen__pb2', 'from . import onen_pb2 as onen__pb2')
with open('onen_proto/onen_pb2_grpc.py', 'w') as f:
    f.write(content)

with open('onen_proto/onen_pb2.py', 'r') as f:
    content = f.read()
content = content.replace('import onen_pb2 as onen__pb2', 'from . import onen_pb2 as onen__pb2')
with open('onen_proto/onen_pb2.py', 'w') as f:
    f.write(content)

print('Fixed')